# The battle radar, tested on real races

Tested on 9 December 2026 on the 23 races of 2026 for which OpenF1 has data (Bahrain and Jeddah are
missing). Every race went lap by lap through the same code that the window uses (`findBattles` in
`src/lib/race.ts`), with the gaps at the finish line.

Calculated from [OpenF1](https://openf1.org/), so these results have its licence: CC BY-NC-SA 4.0.

## Result with the default limits

Limits: now ≤ 1.0 s, over > 1.5 s, coming ≤ 3.0 s, ≥ 0.3 s per lap, within 5 laps.

| | |
|---|---|
| Predictions of a battle per race | 13.8 |
| Came true (within the predicted laps + 2) | 74% |
| Cut short by a pit stop, Safety Car or a car in between | 30% |
| Battles that were announced beforehand | 31% |
| Rows on screen per lap (average) | 3.0 |
| Laps with more battles than rows (5) | 8% |
| Row that disappears and returns within 3 laps | 4% |

By predicted number of laps (right / wrong / cut short):

| Predicted | Right | Wrong | Cut short |
|---|---|---|---|
| 1 lap | 92 | 16 | 33 |
| 2 laps | 35 | 21 | 25 |
| 3 laps | 26 | 10 | 13 |
| 4 laps | 6 | 7 | 17 |
| 5 laps | 6 | 3 | 7 |

## What this says

- What the radar shows is usually right (74%). Predictions of 4 or 5 laps are often cut short by a pit
  stop.
- Most battles cannot be seen coming: a pair only forms after a pit stop or an overtake, or the gap
  disappears in one lap (a mistake, traffic). Even wider limits announce a third at most.
- Other limits change little. Stricter (2.0 s, 0.5 s per lap) gives 89% right but 7 predictions per race;
  wider (4.0 s, 0.2 s per lap) 70% right and 17.6 per race.

| Coming ≤ | Closing ≥ | Within | Per race | Right | Announced |
|---|---|---|---|---|---|
| 2.0 s | 0.3 s | 5 | 10.3 | 82% | 22% |
| 3.0 s | 0.3 s | 3 | 12.7 | 76% | 29% |
| **3.0 s** | **0.3 s** | **5** | **13.8** | **74%** | **31%** |
| 3.0 s | 0.5 s | 5 | 9.8 | 80% | 28% |
| 4.0 s | 0.3 s | 5 | 14.9 | 72% | 32% |

## Run it again

This needs the internet (OpenF1, open source and free) and takes a few minutes:

```
OPENF1=2026 npx vitest run battleReplay.openf1
OPENF1=2026 BATTLE='{"maxLaps":3}' npx vitest run battleReplay.openf1   # with other limits
```

## Limits of this test

- OpenF1 gives the time at the finish line per lap. In a race the window reads the gap from MultiViewer, just
  after the finish line. That should be the same, but the two were not compared.
- Laps with a pit stop come from OpenF1; a missed stop counts as an ordinary lap.
