# User Journey

Try different paths through a feature before building it.

**Use when** walk through branching screens before building a feature.

Each screen has a headline, body and actions. Each action pairs a label with the target screen index. Start with an empty history. Back restores the last screen.

Replace the example data in `state.json` before making a copy. Keep arrays nonempty and indexes zero-based. The view follows the project design.

Verbs: `follow`, `back`, `restart`. Buttons pass a numeric `index` in the verb arguments.
