# Roadmap

Open work on Kition Board, in order. Each item names where its detail lives.

1. **Prove the partial P0 feature:** `board.agent.guard`: its recorded gap lists what the pinned kition-base still permits, refuses falsely or reports imprecisely. Detail in [gaps.md](gaps.md).
2. **Then the P1 features:** `board.agent.environment`, `board.cards`, `board.collab.live`. Detail in [gaps.md](gaps.md).
3. **Close the recorded differences on working features:** 23 features that work record a difference, among them `board.editing` (one undo step for several shapes' type change and for a label with marks), `board.connectors.ends` (the star, cloud, heart, cylinder, pill and the open marks meet their box) and `board.images` (a lent picture in the round trip). The full list is in [gaps.md](gaps.md).
4. **Keep the catalogue complete:** every new engine command joins a feature in `features.yaml` with a case.
