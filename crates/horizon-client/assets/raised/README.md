# Raised's textures

The PNG files here are the textures of the screens of [Raised](https://github.com/yurisuika/Raised)
by Yurisuika (GNU Lesser General Public License v3.0 or later), taken from its repository
(`versions/26.4-fabric`, `assets/raised/textures/gui/sprites/`):

| File here | The mod's texture |
|---|---|
| `select_background.png`, `edit_background.png`, `popup_background.png` | `select/background`, `edit/background`, `popup/background` |
| `select.png`, `select_highlighted.png`, `unselect.png`, `unselect_highlighted.png` | `layer_list/select`, `select_highlighted`, `unselect`, `unselect_highlighted` |
| `position.png` | `font/position` (nine 16 by 16 glyphs) |
| `layer_*.png` | `layer/default`, `layer/minecraft/<name>` |
| `hotbar_selection.png` | `hud/hotbar_selection` (the square selection indicator, 24 by 24; the atlas has it as `hud/hotbar_selection_default`, and a pack's own `hud/hotbar_selection` wins) |

`crates/horizon-client-render/src/raised_screen.rs` puts them in the HUD atlas as
`raised:gui/sprites/<name>`; a resource pack's texture of the same name is used instead.
See `THIRD_PARTY_NOTICES.md`.
