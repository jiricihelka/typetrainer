# doc/ — human-facing documentation

Start here for anything that is neither code nor agent working memory
(`../agents/` is for agents; end-user help lives inside the app itself).

- [`architecture.md`](architecture.md) — what the product is, crate layout,
  key map, roadmap context, open design questions.
- [`recommendation-config.md`](recommendation-config.md) — the five weighted
  criteria behind a pick (`f`), the math they add up to, the saved file.
- [`practice-stats.md`](practice-stats.md) — the situation reduction v1
  decision (lab table) and the post-merge tuning protocol behind the
  weakness recommender.
- [`stats-tab.md`](stats-tab.md) — the stats tab: the EWPM headline and its
  formula, the breadcrumb location bar and drill-down, the named slice
  tree with its in-slice partial metrics, the adaptive chart
  window, the run menu, the run-info page and text viewers, and the mouse.

Keep files here short and dated decisions go to `agents/notes/decisions.md`.
