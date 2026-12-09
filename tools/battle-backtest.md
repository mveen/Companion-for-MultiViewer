# Gevechtenradar getoetst op echte races

Getoetst op 9 december 2026 op de 23 races van 2026 waarvan OpenF1 gegevens heeft
(Bahrein en Jeddah ontbreken). Elke race is ronde voor ronde door dezelfde code
gehaald die het venster gebruikt (`findBattles` in `src/lib/race.ts`), met de
gaten op de finishlijn.

## Uitkomst met de standaardgrenzen

Grenzen: nu ≤ 1,0 s, einde > 1,5 s, op komst ≤ 3,0 s, ≥ 0,3 s per ronde, binnen 5 ronden.

| | |
|---|---|
| Voorspellingen "komt eraan" per race | 13,8 |
| Kwam uit (binnen de voorspelde ronden + 2) | 74% |
| Afgebroken door pitstop, Safety Car of auto ertussen | 30% |
| Gevechten die vooraf werden aangekondigd | 31% |
| Regels in beeld per ronde (gemiddeld) | 3,0 |
| Ronden met meer gevechten dan regels (5) | 8% |
| Regel die binnen 3 ronden verdwijnt en terugkomt | 4% |

Per voorspelde termijn (goed / fout / afgebroken):

| Voorspeld | Goed | Fout | Afgebroken |
|---|---|---|---|
| 1 ronde | 92 | 16 | 33 |
| 2 ronden | 35 | 21 | 25 |
| 3 ronden | 26 | 10 | 13 |
| 4 ronden | 6 | 7 | 17 |
| 5 ronden | 6 | 3 | 7 |

## Wat dit zegt

- Wat de radar laat zien, klopt meestal (74%). Voorspellingen van 4 of 5 ronden
  worden vaak door een pitstop afgebroken.
- De meeste gevechten zijn niet vooraf te zien: een paar ontstaat pas na een
  pitstop of inhaalactie, of het gat valt in één ronde (fout, verkeer). Ook met
  ruimere grenzen wordt hooguit een derde aangekondigd.
- Andere grenzen veranderen weinig. Strenger (2,0 s, 0,5 s per ronde) geeft 89%
  goed maar 7 voorspellingen per race; ruimer (4,0 s, 0,2 s per ronde) 70% goed
  en 17,6 per race.

| Op komst ≤ | Sneller ≥ | Binnen | Per race | Goed | Aangekondigd |
|---|---|---|---|---|---|
| 2,0 s | 0,3 s | 5 | 10,3 | 82% | 22% |
| 3,0 s | 0,3 s | 3 | 12,7 | 76% | 29% |
| **3,0 s** | **0,3 s** | **5** | **13,8** | **74%** | **31%** |
| 3,0 s | 0,5 s | 5 | 9,8 | 80% | 28% |
| 4,0 s | 0,3 s | 5 | 14,9 | 72% | 32% |

## Zelf opnieuw draaien

Hiervoor is internet nodig (OpenF1, open source en gratis). Het duurt een paar minuten:

```bash
cd ~/Documents/GitHub/companion-for-multiviewer && OPENF1=2026 npx vitest run battleReplay.openf1
```

Andere grenzen proberen:

```bash
cd ~/Documents/GitHub/companion-for-multiviewer && OPENF1=2026 BATTLE='{"maxLaps":3}' npx vitest run battleReplay.openf1
```

## Beperkingen

- OpenF1 geeft per ronde de tijd op de finishlijn. Het venster leest in de race
  het gat uit MultiViewer, kort na de finishlijn. Dat zou hetzelfde moeten zijn,
  maar is niet naast elkaar gelegd.
- Pitronden komen uit OpenF1; een gemiste pitstop telt als gewone ronde.
