# The catalog on Starling

The **Catalog** button finds and installs mods, resource packs and shader packs from inside the game
(`game/mod_catalog.rs`). The Mods, Resource Packs and Shader Packs pages of Options each have one, and each opens on its
own shelf. The menus before the game has loaded don't have it. The searching, the compatibility checks and the checked
downloads are the desktop launcher's mod browser: the `starling-catalog` crate compiles `launcher/src/browser.rs` as it
is, without its window, and answers what the browser asks of the rest of the launcher.

## Finding a mod

The screen has four parts (`horizon-client/src/catalog_view.rs` lays them out and draws them; `mod_catalog.rs` says what
is in them): the top bar with the three shelves and the search box, a column of categories at the side, the cards, and,
while something is being added or was just added, a bar at the foot.

- **The column** has **All**, **Installed** (everything in the shelf's folders, whatever put it there), the categories
  with how many mods each has, and the type (Native, Older, Content). For packs it has Modrinth's own categories.
- **The search** on the Mods shelf looks through the whole list as you type. It knows a mod by its name, by what it does
  ("minimap", "tree chop") and by the mods it stands in for ("xaero", "optifine"), and forgives a slip of the finger or
  two. A search from an empty box looks through every category. The packs are searched at Modrinth once you stop typing.
- **The order** is Popular, Newest or A to Z (packs: Popular, Newest, Updated).
- **A card** has the mod's picture, its name, one line on what it does and its button; a tap on the rest opens its page.

What a mod is called, its categories, its line and the words it is also found by are in
`packaging/ios/registry/shelves.txt`, one mod a line, because the registry files most of them under "utility" and names
some by their id. `catalog_shelves.rs` reads it and holds the search. A mod it doesn't list yet still shows: its name and
categories come from the registry's entry. A line with `last` puts a mod after the others under Popular, for one that
does little by itself on a phone.

A flick keeps the list gliding (`starling_catalog::list`, `Roll`). A pack shelf's next page comes by itself near the end
of the list; one that fails keeps the cards and offers Try again. The screen stays clear of the notch and the Dynamic
Island, and has two columns of cards where they fit.

## Where things come from

| Shelf | Where from | Goes to | Then |
|---|---|---|---|
| Mods | Horizon's registry of reviewed mods | `horizon-native-mods/` or `horizon-mods/` | A native mod gets its Compile button ([starling-native-mods.md](starling-native-mods.md)); a content mod loads at the next start |
| Resource packs | Modrinth | `resourcepacks/` | The Resource Packs page lists it at once; the player turns it on |
| Shader packs | Modrinth's Iris and OptiFine packs; a search also finds the registry's | `shaderpacks/` | The player chooses it |

- **Native mods** are only offered on ARM64: the build service makes no library for the other architectures.
- **Java mods aren't offered.** Modrinth's mods are Java: on the desktop their content is ported, and this catalog
  leaves that out.
- **Resource packs for other versions** stay hidden until you turn on **Other versions**. Then each says what it was
  made for.
- **Modrinth's shader packs** aren't in the desktop browser, because the desktop's own format is `.hshader`.
  `starling-catalog` searches them itself, the most downloaded first, downloads the newest ZIP (one made for this
  version of the game, if any), checks its SHA-512 and that it holds a `shaders/` folder. Whether it runs well is up to
  the converter and the phone.
- **What's installed** is listed in the browser's own file, `mod-browser.json`, in the game folder.

## Testing without a phone

`cargo test -p starling-catalog` runs what needs no network, the list's pages and the finger on it among them. The
browser's own tests stay in the launcher's workspace. `cargo test -p horizon-client-render --lib options_ui` covers the
pages' Catalog buttons and the Resource Packs page's list after an install.

`cargo test -p horizon-client-lib --lib -- catalog_shelves:: catalog_view::` covers the search, the categories and the
layout on eight iPhone and iPad screens. With `HORIZON_CATALOG_SHOTS=<folder>` it also paints each of those screens to a
PNG there; `ios-guard.yml` keeps them as the run's `catalog-screens`.
