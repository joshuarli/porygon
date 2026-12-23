# Vendored pkmn/ps

TypeScript sources from [pkmn/ps](https://github.com/pkmn/ps) at
`4b3cd9db67dc772b6ec4e8dd3d6d69e5ee47d424`, MIT (`LICENSE`). Porygon Play's page uses them to read
Showdown's battle protocol, track what one player can see, and build choices.

| Directory | Package | Version | Used for |
| --- | --- | --- | --- |
| `client` | `@pkmn/client` | 0.7.5 | The observable battle state |
| `protocol` | `@pkmn/protocol` | 0.7.5 | Protocol lines and requests |
| `view` | `@pkmn/view` | 0.7.5 | `ChoiceBuilder` and `LogFormatter` |
| `data` | `@pkmn/data` | 0.11.3 | Generation data access |
| `dex` | `@pkmn/dex` and `@pkmn/dex-types` | 0.11.3 | Species, move, item and ability facts |
| `types` | `@pkmn/types` | 5.0.0 | Shared type declarations |

That is the whole closure: these packages depend only on each other. They have no npm runtime
dependency, and nothing is installed from npm to build them.

`dex/data` keeps generation 9 only, because every format of the pinned engine uses it.
Upstream generated that data from Pokémon Showdown at `24c80eef` and Pokémon Showdown Client at
`e6e9bf81`, both MIT. Porygon's mechanics oracle is a different Showdown revision, `7aa073fb`.

## Left out

- `sim`, `randoms` and `mods`: the native engine owns battles, teams and formats.
- `streams`, `login` and `sets`: the page talks to the local service and never edits teams.
- `img`: it only builds URLs for sprites on Showdown's servers. The sprites are not covered by the
  MIT license, so none are copied here. The page builds the URLs itself and loads them at runtime,
  keeping its drawn figures when they are unavailable.
- `integration`: its page under `src/ui` was the model for `play/web/src/observer.ts`. It depends on
  Parcel, the simulator and remote sprites, so its files are not copied.
- `build`, tests, lint settings and the development dependencies of every package.
- `dex/data/learnsets.json`: only team validation reads it, and the native engine validates teams.

## Patches

| Patch | Reason |
| --- | --- |
| `0001-omit-learnsets.patch` | Loading learnsets fails with a clear error, since the file is left out |
| `0002-exact-optional-fling.patch` | The declaration agrees with the code under `exactOptionalPropertyTypes` |
| `0003-current-request-fields.patch` | Current Showdown requests give a Tera type outside `details` and call the picked team size `maxChosenTeamSize`; without this the client forgets a Terastallized Pokémon's state |
| `0004-tera-identity.patch` | A Terastallized Morpeko stays the same Pokémon in later requests, and a broken Illusion takes the Tera type along instead of leaving it on the copied Pokémon |
| `0005-own-disguise-stages.patch` | The first request after a switch reveals which of your own Pokémon wears an Illusion; stat stages it gained while the log named the copied Pokémon now move to it |
| `0006-foe-illusion-guess.patch` | The client guesses which known Pokémon with Illusion is switching in only for the side a request describes. For the foe it could blame one Pokémon's faint on another |

The sources rely on `"useDefineForClassFields": false`: base constructors assign fields that
subclasses redeclare.

## Update

Change `revision` in `update.sh`, run `sh vendor/pkmn-ps/update.sh`, and refresh the versions above.
`sh vendor/pkmn-ps/update.sh --check` compares this directory with the pinned revision. Both need
the network, git and jaq. `files.txt` lists every file taken.
