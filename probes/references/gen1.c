#include <stddef.h>
#include <pkmn.h>

_Static_assert(sizeof(pkmn_gen1_teams) == 216, "immutable teams");
_Static_assert(offsetof(pkmn_gen1_battle, state) == 216, "mutable suffix");
_Static_assert(sizeof(pkmn_gen1_battle_options) == 128, "options");

#ifdef PKMN_SHOWDOWN
_Static_assert(sizeof(pkmn_gen1_state) == 192, "compact state");
_Static_assert(sizeof(pkmn_gen1_battle) == 408, "compact battle");
#else
_Static_assert(sizeof(pkmn_gen1_state) == 256, "cartridge state");
_Static_assert(sizeof(pkmn_gen1_battle) == 472, "cartridge battle");
#endif

typedef uint8_t Choices(const pkmn_gen1_state *, pkmn_player,
                        pkmn_choice_kind, pkmn_choice *, size_t);
typedef pkmn_result Update(pkmn_gen1_state *, const pkmn_gen1_teams *,
                           pkmn_choice, pkmn_choice, pkmn_gen1_battle_options *);

_Static_assert(_Generic(&pkmn_gen1_choices, Choices *: 1, default: 0), "enumerate");
_Static_assert(_Generic(&pkmn_gen1_update, Update *: 1, default: 0), "step");
