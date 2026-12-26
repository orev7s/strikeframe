# Prism break

[Watch the shot](../prism.mp4). The blue shield catches the green beam on frame 51, 850 ms in. The camera, beam and original sound come from the built-in `rail` shot. The [template](prism.fx.in) adds a moving shield, fracture, glass fragments and four sound cues.

Start in the project root with `fx` on your PATH. These commands put every generated file in a fresh folder. The first render produces the 120 background PNGs and stereo WAV used by the template.

```sh
mkdir prism-demo
cp showcase/prism/prism.fx.in prism-demo/prism.fx
cd prism-demo
fx new rail -o rail.fx
fx sequence rail.fx --size 1200x800 --samples 3 --wav -o rail-take
fx frame prism.fx -a hit+3f --samples 3 -o after.png
fx render prism.fx --samples 3 -o prism.mp4
```

Compare `rail-take/00054.png` with `after.png` for the same instant. The MP4 step needs FFmpeg. Use `-o prism.avi` for native output. The [plate guide](../../docs/plates.md) explains how to substitute your own footage.

Try a different shield material without rendering the background again.

```sh
fx sheet prism.fx -a hit-6f,hit,hit+4f,hit+18f -s glass.value=#ff532a -s pearl.value=#ffe787 --size 450x300 -o amber.png
```
