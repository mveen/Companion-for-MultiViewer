# The battle radar, tested on real races

Tested on 9 December 2026 on 23 races of 2026 (all that OpenF1 has), lap by lap, with the same code as the window
(`findBattles` in `src/lib/race.ts`). Calculated from [OpenF1](https://openf1.org/), so these results have its licence:
CC BY-NC-SA 4.0.

With the default limits (coming ≤ 3.0 s, closing ≥ 0.3 s per lap, within 5 laps):

- **74% of the predicted battles came true**, with 13.8 predictions per race. The 30% that a pit stop,
  Safety Car or car in between cut short are left out of that.
- 31% of all battles were announced beforehand. The others appear in one lap, after a stop, an overtake or a mistake.

Other limits change little, so these stay:

| Coming ≤ | Closing ≥ | Within | Per race | Right | Announced |
|---|---|---|---|---|---|
| 2.0 s | 0.3 s | 5 | 10.3 | 82% | 22% |
| 3.0 s | 0.3 s | 3 | 12.7 | 76% | 29% |
| **3.0 s** | **0.3 s** | **5** | **13.8** | **74%** | **31%** |
| 3.0 s | 0.5 s | 5 | 9.8 | 80% | 28% |
| 4.0 s | 0.3 s | 5 | 14.9 | 72% | 32% |

To run it again (needs the internet, takes a few minutes):

```
OPENF1=2026 npx vitest run battleReplay.openf1
OPENF1=2026 BATTLE='{"maxLaps":3}' npx vitest run battleReplay.openf1   # with other limits
```

The window reads the gaps from MultiViewer instead of OpenF1. They should be the same, but were not compared.
