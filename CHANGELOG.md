# Changelog

## 0.3.0

The repository said 0.1.0 while crates.io had 0.2.0 with the same source.

- `evaluate` judges only a hypothesis that passed the gates, and only once.
- Scores outside 0.0 to 1.0, or not a number, give no verdict. `achievement_loss` returns NaN for them.
- A second `submit` of an accepted id no longer replaces it. A rejected one can be fixed and sent again.
- The gates now catch absolute words next to punctuation, blank conditions and a NaN threshold.
- `average_loss` is NaN, not 0.0, when nothing was evaluated.
