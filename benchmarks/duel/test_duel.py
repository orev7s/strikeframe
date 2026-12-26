"""Offline method checks. No render process or artist folder access."""
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

import numpy as np
from PIL import Image

from compare import NAMES, SIZE, check_names, decode, measure, pair_image, summarize
from fixtures import anchor, glb, jewel, project
from record import HERE, LIMIT, bounded, portable, render_args, source_edit
from replay import schedule


class CommonTests(unittest.TestCase):
    def test_shared_input(self):
        self.assertEqual(decode(HERE/'plate.png').size, SIZE)
        self.assertEqual(glb(jewel()), (HERE/'jewel.glb').read_bytes())
        for height, target in [(0, [359.89, 322.60]), (1.2, [358.70, 271.45]),
                               (2.5, [357.32, 211.95])]:
            np.testing.assert_allclose(project(anchor(height)), target, atol=.006)

    def test_source_and_clip(self):
        old = 'one\ntwo\n'
        self.assertEqual(source_edit(old, 'edit', '[["one","é"],["two","3"]]'), 'é\n3\n')
        for pairs in [[['absent', 'x']], [['\n', 'x']], [['one', 'x'], ['absent', 'y']]]:
            with self.assertRaises(ValueError):
                source_edit(old, 'edit', json.dumps(pairs))
        s = 'first ' + '🍁é'*2000 + ' last'
        output, size = bounded(s)
        self.assertTrue(output.startswith('first ') and output.endswith(' last'))
        self.assertEqual(size, len(s.encode()))
        self.assertLessEqual(len(output.encode()), LIMIT)
        self.assertIn('truncated', output)
        private = HERE.parents[1] / '.work' / 'bin'
        self.assertEqual(portable(str(private)), '$LOCAL/bin')

    def test_invocations(self):
        self.assertEqual(list(schedule()), [(0, 'fx'), (0, 'blender'), (1, 'blender'), (1, 'fx'),
                                           (2, 'fx'), (2, 'blender'), (3, 'blender'), (3, 'fx'),
                                           (4, 'fx'), (4, 'blender')])
        self.assertEqual(render_args('fx', 'out', []), [['fx', 'sequence', 'shot.fx', '-o', 'out']])
        self.assertEqual(render_args('blender', 'out', [0, 16])[0][-4:], ['--', 'out', '0', '16'])

    def test_bad_png_and_names(self):
        with TemporaryDirectory() as tmp:
            path = Path(tmp)
            for name in NAMES:
                (path/name).touch()
            check_names(path)
            first = path/NAMES[0]
            Image.new('RGBA', SIZE, (0, 0, 0, 254)).save(first)
            with self.assertRaisesRegex(ValueError, 'alpha'):
                decode(first)
            Image.new('RGB', (720, 479)).save(first)
            with self.assertRaisesRegex(ValueError, 'invalid PNG'):
                decode(first)
            (path/'audio.wav').touch()
            with self.assertRaises(ValueError):
                check_names(path)
            (path/'audio.wav').unlink()
            first.unlink()
            with self.assertRaises(ValueError):
                check_names(path)

    def test_proof_keeps_full_rasters(self):
        plate = decode(HERE/'plate.png')
        pair = pair_image(plate, plate, 16)
        for x in (0, 720):
            self.assertEqual(pair.crop((x, 40, x+720, 520)).tobytes(), plate.tobytes())


class MetricTests(unittest.TestCase):
    def setUp(self):
        self.bg = np.full((4, 5, 3), 128, dtype=np.uint8)
        self.a = self.bg.copy()
        self.b = self.bg.copy()

    def test_union_and_signed_math(self):
        self.a[0, 0, 0] -= 12
        self.b[0, 0, 1] += 48
        self.b[0, 1, 0] -= 11
        self.b[0, 3, 0] += 60
        r = measure(16, self.bg, self.a, self.b)
        self.assertAlmostEqual(r['full_mae'], 131/60)
        self.assertEqual(r['t12_union'], 2)
        self.assertEqual(r['t12_iou'], .5)
        self.assertEqual(r['t12_union_mae'], 20)
        self.assertEqual(r['t12_center_px'], 1.5)
        self.assertEqual(r['t12_width_px'], 3)
        self.assertEqual(r['t12_blender_right'], 4)
        self.assertEqual(r['t12_fx_energy'], 12)
        self.assertEqual(r['t48_iou'], 0)
        self.assertIsNone(r['t48_center_px'])

    def test_timing_and_empty_frames(self):
        self.a[0, 0] += 12
        self.b[1, 0] += 12
        rows = [measure(0, self.bg, self.bg, self.bg),
                measure(1, self.bg, self.a, self.bg),
                measure(2, self.bg, self.a, self.b),
                measure(3, self.bg, self.a, self.a)]
        result = summarize(rows)
        self.assertIsNone(rows[0]['t12_iou'])
        self.assertEqual(result['t12']['iou'], dict(mean=1/3, frames=3))
        self.assertEqual(result['t12']['center_px'], dict(mean=.5, frames=2))
        self.assertEqual(result['t48']['iou'], dict(mean=None, frames=0))
        self.assertEqual(result['t12']['frames']['blender_minus_fx']['first'], 1)
        self.assertEqual(result['t12']['frames']['fx']['peak_area'], 1)
        self.assertEqual(result['t12']['frames']['fx']['peak_energy'], 1)
        self.assertEqual(result['rest']['fx']['violations'], {1: 1, 2: 1, 3: 1})


if __name__ == '__main__':
    unittest.main()
