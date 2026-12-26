# Put several effects on one timeline

`fx assemble` writes an ordinary, editable `scene.fx` and only the local media it references. Give it a fresh directory outside any batch or job. It never starts a render or needs FFmpeg.

## Take the keepers from a batch

After the [batch walkthrough](batch.md#try-the-example), use the shot names directly.

```sh
fx assemble frost=studio/shots/frost ink@1s=studio/shots/ink -o keepers
fx check keepers/scene.fx --audio
fx sheet keepers/scene.fx -a frost_hit,ink_hit,ink_hit+7f,end -o keepers.png
```

A shot folder or standalone `fx run` folder must be idle and at `waiting` or `done`. Assembly uses the working scene reported by `fx status`, including saved approvals and `set` edits. Temporary `-s` preview overrides stay out. Assembly holds a read lock and checks the scene against its command receipt. It leaves the job and its approval state alone. For a specific earlier version, supply that version's scene file directly.

## Move an effect or its hit

```sh
fx assemble cut=@strike ice@36f=@frost -o pair
fx check pair/scene.fx --show cut_blade.width,ice_hit.at
fx frame pair/scene.fx -a ice_hit -o contact.png
fx patch pair/scene.fx ice.at=24f cut_blade.width=.55 -o pair/earlier.fx
fx patch pair/earlier.fx ice_hit.at=ice+56f -o pair/retimed.fx
fx check pair/retimed.fx --audio
```

Use `NAME[@START]=SOURCE` for each group. A start is absolute, defaults to zero and accepts nonnegative seconds, milliseconds or frames. Quote the entire argument for spaces, as in `"ice@600ms=my takes/frost.fx"`. Use `./` before literal paths starting with `@`, `-` or containing `=`.

The first command returns one JSON line.

```json
{"assets":0,"duration":3.25,"fps":60,"groups":["cut","ice"],"hits":["cut_hit","ice_hit"],"overrides":{"ice":["bloom"]},"scene":"pair/scene.fx","sounds":13,"view_from":"cut","visuals":29}
```

* Each group name is a start mark. Moving `ice.at` moves all ice visuals and sounds together. `ice_hit.at=ice+56f` places the impact 56 frames into that group, one frame earlier than the preset. Its linked approach, freeze and shatter follow it. A plain value like `ice_hit.at=1s` pins the hit to absolute time.
* Each original ID gets a group prefix. Use `fx check FILE --ids` to see them. Marks keep their links and each source's `end` becomes a local offset. Implicit layer and cue seeds become explicit to preserve the original variations. When one variable needs two different rewrites, the later use gets its own literal value.
* The timeline ends when the last input finishes. Each end time is its start plus its original duration. Check `--audio` for existing clipped tails. Moving marks later with `patch` leaves the duration fixed, so lengthen `scene.dur` in the same edit when needed. A longer timeline can expose tails previously cut by an input's end.
* All inputs share one fps. The first supplies size, background and bloom. The reply identifies conflicting settings under `overrides`. Here frost uses the cut's bloom. Layers follow input order within the renderer's usual passes. Light spill, masks, refraction and the final audio limiter operate on the combined scene.
* If using a plate, put it first at zero and fit every other scene within its duration. Its placement curves span that entire clock. Moving the first start mark later in an editor moves its effects while the plate stays at zero.

The `hits` list tracks input marks named exactly `hit`. Copying this timeline with `fx assemble pair/scene.fx -o copy` returns `"hits":[]` but keeps `cut_hit` and `ice_hit`. Find their times under `marks` in `fx check copy/scene.fx` and preview both with `fx sheet copy/scene.fx -a cut_hit,ice_hit -o hits.png`.

## Hand off one scene

```sh
fx assemble "my takes/final.fx" -o kit
fx check kit/scene.fx --ids --audio
fx compare "my takes/final.fx" kit/scene.fx --all-frames
```

A single unnamed source keeps the original IDs of all used rows. Comments and unused variables are omitted. The command copies referenced regular PNG sprites, plate stills or numbered plate frames, OBJ and GLB meshes, and WAV files, including muted rows. Repeated ordinary file paths share a copy. Files with the same name in different folders stay distinct. Numbered plate sequences include only the declared range.

Move the **whole directory**. Paths in its scene are relative to that file. Use trusted local sources and keep them stable until assembly finishes. Copied files retain their original bytes and metadata, including all audio outside a WAV cue's playback selection. Review those assets before sharing. For a shorter source WAV, trim with `fx import` first and use that new file in your scene.

## Twelve petals in one shot

Open the [editable bloom](../examples/assembly/bloom.fx) as a standalone scene. Recreate the [900×600 showcase frame](../showcase/bloom.png), then turn just the top petal cyan.

```sh
fx frame examples/assembly/bloom.fx -a 37f --samples 3 -o original.png
fx frame examples/assembly/bloom.fx -a 37f --samples 3 -s p3_hue.value=#4edcee -o cyan.png
```

### Rebuild from one petal

From the source tree, vary the angle, color and sound of [one petal](../examples/assembly/petal.fx) in a POSIX shell. The twelve inputs enter one frame apart. At 37f all twelve petals, their lighting and their sparks overlap.

```sh
mkdir petals
set --
i=0
while [ "$i" -lt 12 ]; do
  a=$((i * 30))
  case $((i % 3)) in
    0) color=ffa441;;
    1) color=fb5266;;
    2) color=ec3162;;
  esac
  fx patch examples/assembly/petal.fx \
    "turn.value=~$((a-24)),$a,$((a+11)),$((a+29))" \
    "hue.value=#$color" "snap.pitch=$((10-i*2))" "scene.seed=$((35+i))" \
    -o "petals/$i.fx" >/dev/null
  set -- "$@" "p$i@${i}f=petals/$i.fx"
  i=$((i+1))
done
fx assemble "$@" -o bloom
fx frame bloom/scene.fx -a 37f --samples 3 -o bloom.png
fx render bloom/scene.fx --size 600x400 -o bloom.avi
```

The result is a 107-frame timeline with 48 visual layers and 48 sound cues.

## Limits

* 1–32 inputs. Use ordinary scene IDs for names, excluding `scene` and `end`. Keep generated IDs unique and within 64 characters, including the prefix.
* Normal scene limits apply after assembly, including 60 s, 256 statements, 1 MiB, 96 active sound cues, 16 distinct masks, 100,000 particles and 786,432 simultaneous fluid cells. Each group adds one start mark.
* Up to 4 GiB of copied media. Use matching file extensions, regular files and no symlinked media files. Maximum file sizes are 32 MiB per mesh, 64 MiB per PNG and 256 MiB per WAV. The [plate](plates.md) and [mesh](meshes.md) limits still apply. Assembly budgets overlapping visible mesh intervals conservatively, including transparent moments. Frame-dependent raster work and WAV cue selections still need a render or audio check.
