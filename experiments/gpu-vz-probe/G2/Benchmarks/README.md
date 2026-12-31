# Offline frame comparison

From `experiments/gpu-vz-probe/G2`, using the original local assessments and logs:

```sh
python3 -B Benchmarks/Compare.py --stress p019 a020 a021 p022 --wsi a191 a193 --wsi p190 p194 --wine pair-1798283812945061000 pair-1798283824948828000 --venus 192 195 196 --table
python3 -B -m unittest discover -s Benchmarks -v
```

Omit `--table` for JSON with controls, clocks, evidence hashes, telemetry, sample
counts and candidate-minus-reference interval differences. Selectors are independent.
The reader replays checks, not workloads; it neither seals new runs nor certifies disks.
No comparison between groups, even at equal resolution. Missing measurements are null.

## Interpretation

Intervals use both endpoints after warmup within one run and clock. Percentiles
are nearest rank (ceil(p*n/100)). Average rate is n*1e9/sum(interval_ns).
For 1% and 0.1% lows use that formula on the largest floor(n/100) and
floor(n/1000) intervals respectively. Zero tail samples means insufficient data;
one or two samples are descriptive extremes, not stable estimates. These are
not percentiles of instantaneous FPS. Only `display` uses FPS.

- Sustained 1080p vkcube: two boots per treatment, 2,880 intervals each.
  Trace / paced Host receipt averages 59.712 / 59.727 receipts/s; 1% lows
  34.366 / 35.911 (28 samples); 0.1% lows 14.571 / 12.632 (2 samples).
  Host scheduled synthetic key to changed-frame receipt P95: 52.772 / 20.578 ms.
  This is not physical input latency. Short KosmicKrisp vs MoltenVK captures use
  119 intervals each, matched within pacing mode. No usable display feedback in
  either set. Metal callback time is not GPU time or scanout.
- Guest copy GB/s = 1920*1080*4 bytes per copy divided by mean timed memcpy ns;
  not end-to-end bandwidth. Peak blob bytes and resources at shutdown are not RSS
  or an allocation count. No CPU/GPU execution, power or shader-stutter inference.
- Offscreen: 4 blocks of 150 iterations, excluding the first 15 of each. The
  full serial period includes fence wait, checks and loop overhead. Submit-to-fence
  is separate. Direct / Wine: 1763.455 / 1341.897 iterations/s in native-first,
  1565.276 / 1572.692 in Wine-first. No consistent ordering. Each Venus run has
  its own direct control. Timers, runtimes and library builds can differ; compare
  only same-work durations within a pair. No 0.1% low at n=540. No game FPS.

## Other captures

`python3 -B Benchmarks/Compare.py --series before.json after.json` accepts one
object per file. Supply distinct `run` and descriptive `backend` strings, a named
`clock` (or null), a `boundary` of `display`, `host_receipt`, `guest_commit` or
`serial_period`, and a nonempty `intervals_ns` array of measured durations (>=1 ns).
Use only steady, consecutive observations; do not bridge gaps or boots. Display
means actual presentation feedback, not a submit, callback or refresh setting.

`controls` holds strings for `app`, `version`, `scene`, `resolution`, `quality`,
`device`, `pacing` and `sampling` (including warmup); add other fixed controls
as needed. Unknown controls use null. Missing or differing controls, clock or
boundary suppress deltas. These declarations are not independently verified.
Optional `telemetry` maps each measured name from `Compare.TELEMETRY` to an object
with a named `clock` and nonnegative `values` array in the indicated units.
