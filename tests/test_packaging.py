"""Run with python3 tests/test_packaging.py from an unpacked source release."""
import hashlib
import importlib.util
from pathlib import Path
import tarfile
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("bundle", ROOT / "tools/packaging.py")
bundle = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bundle)


class PackagingTests(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory(prefix="archive tests ")
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name).resolve()

    def test_both_editions_include_helpers_assets_and_guides(self):
        files = bundle.shared_inputs()
        bundle.check_links(files | bundle.collect("crates/*/README.md"))
        for name in (
            "tools/blender_composite.py", "tools/blender_lights.py",
            "tools/benchmark_batch.py", "tools/reel.py",
            "tools/fixtures/corona.fx", "showcase/game-kit/manifest.json",
            "showcase/reel.mp4", "showcase/foley.wav", "examples/foley.batch",
            "examples/studio.batch", "docs/blender.md", "skills/strikeframe/SKILL.md",
            "examples/mesh/sunwing.glb", "examples/moonfall/moon.glb",
            "examples/lighting/sunwing.fx", "examples/lighting/sweep.fx",
            "docs/blender-lights.md", "docs/lighting.md", "docs/discovery.md",
            "showcase/lighting.png", "showcase/lighting.mp4", "showcase/duel.mp4",
        ):
            self.assertIn(name, files)

    def test_duel_sources_receipts_and_both_proof_sets(self):
        files = bundle.shared_inputs()
        prefix = "benchmarks/duel/"
        primary = set("""
            brief.md methods.md
            jewel.glb plate.png poses.png fx/shot.fx blender/shot.py
            audit.py compare.py fixtures.py record.py replay.py test_duel.py verify.py
            results/fx/audit.json results/fx/events.jsonl
            results/blender/audit.json results/blender/events.jsonl
            results/interrupted/attempts.jsonl results/interrupted/environment.json
            results/memory.csv results/detail.png
        """.split())
        proof = (
            "attempts.jsonl", "environment.json", "timing.json",
            "comparison/frames.csv", "comparison/summary.json", "comparison/motion.png",
            "comparison/pair-16.png", "comparison/pair-23.png",
        )
        primary.update("results/" + name for name in proof)
        expected = primary | {"README.md", "REPEAT.md", "SHA256SUMS", "operator.md"}
        expected.update("repeat/" + name for name in proof)
        self.assertEqual({k.removeprefix(prefix) for k in files if k.startswith(prefix)}, expected)
        # Resolve checksums against packaged bytes only, never read paths from the manifest.
        checked = set()
        for line in files[prefix + "SHA256SUMS"].decode().splitlines():
            digest, name = line.split("  ", 1)
            self.assertIn(name, files)
            self.assertNotIn(name, checked)
            self.assertEqual(hashlib.sha256(files[name]).hexdigest(), digest, name)
            checked.add(name)
        self.assertLessEqual({prefix + k for k in primary} | {"showcase/duel.mp4"}, checked)

    def test_new_guides_and_scenes_ship_without_local_renders(self):
        with patch.object(bundle, "ROOT", self.root):
            expected = {name for name in bundle.COMMON.split() if "*" not in name}
            expected.update({"docs/lighting.md", "examples/look/day/prop.glb",
                             "examples/look/day/shot.fx", "examples/look/day/shot.plan"})
            extras = {
                "showcase/local.wav", "showcase/duel-draft.mp4", "examples/out/preview.png",
                "docs/key.txt", "benchmarks/duel/local.py", "benchmarks/duel/fx/draft.fx",
                "benchmarks/duel/blender/preview.png", "benchmarks/duel/results/private.jsonl",
                "benchmarks/duel/repeat/round-1/fx/00000.png",
                "benchmarks/duel/repeat/comparison/draft.png",
            }
            for name in expected | extras:
                path = self.root / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(b"fixture")
            self.assertEqual(set(bundle.shared_inputs()), expected)
            draft = self.root / "examples/draft.fx"
            draft.touch()
            with self.assertRaisesRegex(ValueError, "unlisted embedded preset"):
                bundle.shared_inputs()
            draft.unlink()
            for name in ("tools/reel.py", "benchmarks/duel/results/fx/events.jsonl",
                         "benchmarks/duel/repeat/comparison/motion.png"):
                path = self.root / name
                path.unlink()
                with self.assertRaisesRegex(ValueError, "missing release input"):
                    bundle.shared_inputs()
                path.write_bytes(b"fixture")

    def test_symlinks_hidden_files_and_broken_links_fail(self):
        with patch.object(bundle, "ROOT", self.root):
            (self.root / ".draft").write_bytes(b"private")
            (self.root / "draft").symlink_to(".draft")
            for name in ("draft", ".draft"):
                with self.assertRaisesRegex(ValueError, "unsafe release input"):
                    bundle.collect(name)
        with self.assertRaisesRegex(ValueError, "missing release file"):
            bundle.check_links({"docs/a.md": b"[clip](../showcase/missing.mp4)"})

    def test_reject_private_content(self):
        for i, data in enumerate((b"/home" + b"/person/name", b"ghp" + b"_" + b"x" * 32)):
            with self.assertRaisesRegex(ValueError, "local path or possible credential"):
                bundle.archive(self.root, str(i), {"README.md": data})

    def test_reproducible_archive_order_contents_and_modes(self):
        files = {"fx": b"executable", "docs/guide.md": b"guide"}
        first = self.root / "first"
        first.mkdir()
        manifest = bundle.archive(first, "demo", files)
        bundle.archive(self.root, "demo", dict(reversed(files.items())))
        path = self.root / "demo.tar.gz"
        data = path.read_bytes()
        self.assertEqual(data, (first / path.name).read_bytes())
        self.assertEqual(manifest, f"{hashlib.sha256(data).hexdigest()}  {path.name}\n")
        with tarfile.open(path) as archive:
            self.assertEqual(archive.getnames(), ["demo/docs/guide.md", "demo/fx"])
            for member in archive.getmembers():
                name = member.name.removeprefix("demo/")
                self.assertEqual(archive.extractfile(member).read(), files[name])
                self.assertEqual(member.mode, 0o755 if name == "fx" else 0o644)
                self.assertEqual((member.mtime, member.uid, member.gid), (0, 0, 0))


if __name__ == "__main__":
    unittest.main()
