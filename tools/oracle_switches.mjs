export function checkSwitches(Battle, battle, id, choice, switches) {
    const request = battle.getSide(id).activeRequest;
    if (!request?.active?.[0]?.maybeTrapped) return;
    for (const [slot, mon] of request.side.pokemon.entries()) {
        if (mon.active || mon.condition === '0 fnt') continue;
        const copy = Battle.fromJSON(battle.toJSON());
        const side = copy.getSide(id);
        const updates = [];
        copy.send = (kind, text) => updates.push([kind, text]);
        const accepted = side.choose(`switch ${slot + 1}`);
        if (accepted) {
            if (updates.length || !side.choice.cantUndo || side.choice.actions[0].target.position !== slot) {
                throw new Error(`Unexpected switch at choice ${choice}`);
            }
        } else {
            const active = side.activeRequest.active[0];
            if (!active.trapped || active.maybeTrapped || !side.activeRequest.update ||
                updates.length !== 2 || updates.some(([kind]) => kind !== 'sideupdate') ||
                !updates[0][1].startsWith(`${id}\n|error|[Unavailable choice] Can't switch: The active Pokémon is trapped`) ||
                !updates[1][1].startsWith(`${id}\n|request|`)) {
                throw new Error(`Unexpected refusal at choice ${choice}`);
            }
        }
        switches.push(`|switchcheck|${choice}|${id}|${slot + 1}|${accepted ? 'accepted' : 'trapped'}`);
    }
}
