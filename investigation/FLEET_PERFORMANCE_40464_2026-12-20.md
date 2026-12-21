# Active fleet performance on Steam 40464

## How to repeat the runs

Use the local two-player rig with a copy of the same 157,116,854-byte
October test save from the [October trials](PERFORMANCE_2026-10-28.md),
the stored camera and no zoom. After each run a read-only census found
66 vehicles and 25 lines on a 20,480 m square map. Both the foreground
host and the background guest run on this one PC. These measurements
include competition between the processes. A player's normal PC running
one game may behave differently.

Use release builds, the same Lua mod apart from the stated change, the
default diagnostic settings plus TPF3MP_HOOK_STEP_TRACE=1, and no
per-entry road recorder. The room reserializes the fixture each time.
Compare peers within a run. At each speed let both clients settle for
16 seconds, then sample for 100 seconds. Advance from 1x to 2x to 4x
and pause after flushing the final trace window. Keep the primary game
focused. No cargo builds, tests, game controls, console or screenshots
during a measurement window.

- A uses the hook and lane reader from the 53,600-step test.
- B groups adjacent reads in the road entry path. Rolling checks reuse
  constructions only within a tile read, avoid per-edge timers and
  repeated reads of a vehicle's path position and a line's stops. The
  scan still covers every tile and all the same rows.

- C uses B with the existing experimental batch limit of 8 on both
  clients. Ordered barriers and replay can still take 16. Setup lasted
  longer, so the first sample starts at step 538 instead of 272 or 285.
  The final census counted 5,785 simulated people in C and 5,774 in A
  and B. Use this trial to identify remaining stalls. It is not a
  frame-for-frame repeat.

## Simulation

Align the hook's monotonic clock with the median timestamp offset of its
unbuffered interval lines. Step traces are logged 50 calls at a time,
so using the log prefix alone would shift calls by several seconds.
Count positive calls by their start time. Use their actual update count
for throughput and time per update. Keep full maxima. The last two
columns show positive call median, p95 and maximum and the p95 and
maximum gap between consecutive positive calls. Percentiles use nearest
rank. The step ranges may differ because the room waits for its slower
member. Hook, check and road averages use whole diagnostic windows,
weighted by updates, scan samples and appends respectively. They overlap
simulation time and should not be added together.

| Run | Peer | Speed | Steps | Updates/s | Game ms/update | Hook ms/update | Scan ms/sample | Road us/append | Calls | Duration ms | Gap ms |
|---|---|---|---|---:|---:|---:|---:|---:|---:|---|---|
| A | P1 | 1x | 272–772 | 5.00 | 28.31 | 0.420 | 2.413 | 0.321 | 501 | 27.5/35.3/110.8 | 219.9/237.4 |
| A | P2 | 1x | 270–770 | 5.00 | 36.38 | 0.484 | 2.500 | 0.393 | 501 | 34.9/48.9/162.6 | 234.3/301.0 |
| A | P1 | 2x | 937–1936 | 9.99 | 28.91 | 0.399 | 2.492 | 0.324 | 500 | 56.0/75.0/129.7 | 221.9/244.7 |
| A | P2 | 2x | 937–1936 | 9.99 | 41.97 | 0.497 | 3.196 | 0.386 | 500 | 79.4/124.8/227.8 | 255.2/340.2 |
| A | P1 | 4x | 2246–4026 | 17.79 | 28.91 | 0.365 | 2.571 | 0.319 | 662 | 79.5/118.3/978.7 | 214.3/657.1 |
| A | P2 | 4x | 2217–4016 | 17.98 | 47.38 | 0.477 | 4.183 | 0.413 | 214 | 233.6/837.6/903.9 | 942.7/1023.4 |
| B | P1 | 1x | 285–785 | 5.00 | 27.30 | 0.391 | 2.313 | 0.262 | 501 | 26.5/33.9/116.0 | 220.9/237.2 |
| B | P2 | 1x | 284–784 | 5.00 | 41.13 | 0.469 | 2.798 | 0.325 | 501 | 38.2/62.5/166.2 | 291.7/446.5 |
| B | P1 | 2x | 951–1950 | 9.99 | 28.27 | 0.372 | 2.401 | 0.259 | 500 | 54.8/71.2/134.3 | 223.0/243.2 |
| B | P2 | 2x | 943–1952 | 10.09 | 47.26 | 0.564 | 3.593 | 0.382 | 506 | 90.1/143.1/343.6 | 289.3/415.5 |
| B | P1 | 4x | 2227–3849 | 16.21 | 27.83 | 0.354 | 2.448 | 0.259 | 598 | 77.8/118.7/255.4 | 310.1/1089.7 |
| B | P2 | 4x | 2201–3832 | 16.29 | 53.11 | 0.494 | 4.509 | 0.403 | 170 | 301.9/1080.2/1482.2 | 1207.7/1604.7 |
| C | P1 | 1x | 538–1038 | 5.00 | 26.87 | 0.395 | 2.224 | 0.270 | 501 | 26.2/32.9/115.7 | 218.1/235.8 |
| C | P2 | 1x | 537–1036 | 5.00 | 39.72 | 0.547 | 2.818 | 0.378 | 500 | 38.0/53.2/168.8 | 252.5/410.2 |
| C | P1 | 2x | 1203–2202 | 9.99 | 29.51 | 0.380 | 2.426 | 0.273 | 500 | 57.3/75.3/129.7 | 221.2/241.3 |
| C | P2 | 2x | 1203–2202 | 9.99 | 44.49 | 0.503 | 3.254 | 0.369 | 501 | 84.7/128.9/397.9 | 274.5/455.4 |
| C | P1 | 4x | 2512–4177 | 16.64 | 29.46 | 0.354 | 2.480 | 0.270 | 662 | 75.2/110.3/1004.6 | 224.2/1385.2 |
| C | P2 | 4x | 2483–4145 | 16.61 | 48.44 | 0.455 | 4.284 | 0.365 | 224 | 362.1/516.5/2160.9 | 701.0/2421.6 |

## Presentation and memory

FPS uses total frames divided by time from complete motion windows.
Frame times show the median of each window's p95 and p99, then the
single worst frame across those windows. CPU is process CPU time per
second in logical cores. The final two columns give the highest samples
of the working set and private bytes, taken every five seconds.

| Run | Peer | Speed | Motion windows | FPS | Frame ms | CPU | Working set MiB | Private MiB |
|---|---|---|---:|---:|---|---:|---:|---:|
| A | P1 | 1x | 9 | 36.8 | 31.7/36.7/46.6 | 5.21 | 5166 | 8090 |
| A | P2 | 1x | 9 | 21.8 | 60.0/73.8/135.2 | 3.62 | 5364 | 8227 |
| A | P1 | 2x | 9 | 35.5 | 32.4/37.9/58.2 | 5.74 | 5170 | 8094 |
| A | P2 | 2x | 8 | 18.1 | 81.8/104.7/156.5 | 3.93 | 5395 | 8258 |
| A | P1 | 4x | 9 | 33.4 | 35.1/42.2/87.9 | 6.86 | 5286 | 8211 |
| A | P2 | 4x | 9 | 15.5 | 104.5/126.3/211.3 | 4.66 | 5509 | 8372 |
| B | P1 | 1x | 9 | 37.5 | 32.5/36.7/46.5 | 5.25 | 5234 | 8147 |
| B | P2 | 1x | 9 | 16.3 | 109.3/141.8/308.2 | 2.98 | 5155 | 8012 |
| B | P1 | 2x | 9 | 35.6 | 34.0/38.7/54.9 | 5.77 | 5255 | 8168 |
| B | P2 | 2x | 9 | 15.1 | 106.9/127.2/274.2 | 3.60 | 5217 | 8074 |
| B | P1 | 4x | 9 | 31.5 | 37.1/43.8/78.4 | 6.49 | 5300 | 8213 |
| B | P2 | 4x | 8 | 14.6 | 115.1/157.7/463.1 | 4.16 | 5354 | 8213 |
| C | P1 | 1x | 9 | 39.1 | 30.5/34.8/45.9 | 5.45 | 5231 | 8156 |
| C | P2 | 1x | 9 | 18.9 | 74.1/99.2/141.1 | 3.42 | 5167 | 8025 |
| C | P1 | 2x | 9 | 36.1 | 32.8/36.8/51.8 | 5.77 | 5256 | 8181 |
| C | P2 | 2x | 9 | 16.2 | 95.2/118.4/196.6 | 3.61 | 5223 | 8082 |
| C | P1 | 4x | 9 | 34.3 | 34.1/39.5/75.8 | 6.80 | 5334 | 8260 |
| C | P2 | 4x | 8 | 14.1 | 121.3/156.1/296.8 | 4.27 | 5391 | 8252 |

## Startup and checks

| Run | Host save ms | Host load ms | Guest load ms | Common 50-step windows | Differences |
|---|---:|---:|---:|---:|---:|
| A | 6,237 | 39,078 | 54,389 | 85 | 0 |
| B | 6,926 | 38,950 | 57,560 | 81 | 0 |
| C | 6,694 | 38,872 | 58,201 | 88 | 0 |

All shared rolling signatures and free-ID queues matched in all three runs.
A had 30 wait and three reserve calls on the host plus two replay calls
on the guest at 4x. B had 77 wait, two reserve and one action call on
the host plus one replay call on the guest. The slower guest spent
47.38 ms per update in A and 53.11 ms in B at 4x. At the requested
20 updates/s there is only 50 ms for an entire update, including work
outside the simulation. These runs show a cheaper road append on both
clients. The foreground game also spent less time on rolling checks.
The guest received less CPU time, with worse performance and longer
frame tails. The runs do not establish an overall frame-rate gain.

With the experimental limit, the guest's 4x p95 call gap fell from
1,208 ms in B to 701 ms in C. The longest gap reached 2,422 ms.
A barrier at step 4,017 took 16 updates in 2,161 ms, of which
2,160.8 ms were in the game. The first client also spent 1,004.5 ms in
three updates starting at 4,024. B did not sample that far. The guest
managed 16.61 updates/s in C. This does not justify changing the
default or reducing throughput at barriers during rejoin. A further
trial should align the 4x window across that same simulation period
and test a foreground client on a second PC.
