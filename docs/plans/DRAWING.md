# Drawing without old OpenGL

Step 1 of the [roadmap](../../ROADMAP.md). Branch `next-drawing`, merged into `next` when all checks below pass.

## Why

`vigil-ui` calls OpenGL 1.x directly, several times for every corner of every shape. That works only in the old profile that 1.8.9 uses:
1.21.11 has a core profile (no `glBegin`), 26.2 and later can run on Vulkan, and hosted runners have neither, so no page is
compared there.

## The cut

The toolkit records a frame, a back end draws it.

| Part | File | Knows OpenGL |
|---|---|---|
| The list: vertices, indices, commands, texture changes | `vigil-ui/src/draw.rs` | no |
| Shapes, text, clipping: write the list | `gfx.rs`, `font.rs` | no |
| Old OpenGL (1.8.9, the launcher, the previews) | `gl1.rs` | yes |
| In memory, without a graphics card (tests) | `soft.rs` | no |
| Modern OpenGL (3.2 core: 1.21.11 to 26.1.2, and later on request) | `gl3.rs`, `sys/modern.rs` | yes |
| Which of the two: asked at the first frame | `gl.rs` | yes |

* **A vertex** holds a position in pixels, a texture position and a colour, all `f32`. Colours stay `f32`: 8 bits would move rounding and
  break pixel equality.
* **A command** draws a run of triangles with one texture and one clip rectangle, or blurs what is on the screen (the menu's
  backdrop). Neighbouring shapes with the same texture and clip share a command.
* **Textures**: the toolkit's own have numbers of their own; the list carries their contents and changes (only the changed
  part). The game's (players' faces) are passed through by the game's number.
* **Nothing is drawn before the frame is complete.** A failure halfway leaves nothing on the screen, and the game's OpenGL state is
  untouched while pages ask the game for data. Until now it was changed during that time.

Order: 1. the list and `gl1`; 2. speed; 3. `soft` and its references in CI; 4. `gl3`. All done 2026-12-23. 5. Vulkan.

**Vulkan** is decided by a trial in a running 26.x game (hand the triangles to the game's own renderer, else hook the present call). It needs Vigil
to run in such a game, so the trial moves to roadmap step 8; the list is what either way needs.

## Checks

| | Check | Passes when |
|---|---|---|
| D1 | The list and `gl1` against the old version, before anything else was changed | every frozen frame equal, tolerance 0. **Done** 2026-12-23: 774 toolkit, 1,214 page and 245 launcher captures |
| D2 | `toolkit_parity` with a graphics card: every frame drawn while the game uses vertex arrays, buffers, a shader, other texture units, a stencil … | the frame close to the one drawn in memory, and every value as before afterwards |
| D3 | The pages in the preview, old and new in turn; `runtime_perf` | no page slower |
| D4 | `runtime_failure` | a failure inside the frame: that frame shows nothing of Vigil, the next is complete |
| D5 | The graphics card's frame against the one drawn in memory: every gallery scene, page and launcher state | at most 1 value in 20,000 more than 8 of 255 apart |
| D6 | The frames drawn in memory, on hosted runners | equal to the references |
| D7 | `toolkit_parity_core`: `gl3` in a context that has only modern OpenGL, 3.2 and 4.6, with a state check like D2's | as D5, and no OpenGL error (the game writes them to its log). **Done**: 344 captures, at most 2 of 255 apart; also 3.3, 4.1 and 4.5 by hand |
| D8 | `runtime_ui_memory`, `runtime_ui_memory_core`: each page for 300 and for 1500 frames | the memory does not grow with the frames, and stays under a fixed limit |

**Memory.** The first version handed the vertices over as pointers into memory. The driver then copied all of them at every draw call: 8 GB for one
preview, and a frozen computer (2026-12-23). So: OpenGL's own buffers, three by turns, refilled only when the card is done with them; every
test program that draws limits its own memory before anything else (`sys::limit_memory`); D8.

## What it brought (D3, development machine, scale 1.4)

| | 1.0-dev.36 | Now |
|---|---|---|
| Overview, a frame | 7.9 ms | 2.9 ms |
| Overlay with the menu closed, a frame | 1.4 ms | 0.6 ms |
| Memory of the preview, Overview | 340 MB | 220 MB |
| Corners of a frame, Overview | 226,000 | 41,000 |

Modern OpenGL takes the same time as the old one (measured in turns: 1.6 to 2.1 ms a frame with both, scale 1).

`runtime_perf` (the probe game, against the times of the C++ version): 0.82 ms a frame instead of 0.89 ms, the world pass 0.091 ms instead of
0.099 ms.

A chart's line was drawn point by point, each with two round ends, on top of each other: thicker than meant, with jagged edges. Now a line is one
band, with a round joint only where it turns sharply, and a chart draws only the points that can be told apart. This, and dots of eight corners,
moves edges by a fraction of a pixel; everything before it was equal to the C++ toolkit's frames.

The world highlight (`vigil-runtime/src/game/world_render.rs`) stays as it is until the first modern version needs it.
