const { Generations, Pokemon, Move, calculate } = require("@smogon/calc");
const gen = Generations.get(9);
const types = "Normal Fire Water Electric Grass Ice Fighting Poison Ground Flying Psychic Bug Rock Ghost Dragon Dark Steel Fairy".split(" ");
for (const attack of types) {
    const chart = gen.types.get(attack.toLowerCase()).effectiveness;
    console.log(types.map(t => chart[t] * 100).join(" "));
}
for (const [species, move, target] of [
    ["Charizard", "Flamethrower", "Ferrothorn"],
    ["Charizard", "Flamethrower", "Kingdra"],
    ["Charizard", "Flamethrower", "Snorlax"],
    ["Snorlax", "Earthquake", "Raichu"],
    ["Snorlax", "Body Slam", "Tyranitar"],
    ["Snorlax", "Body Slam", "Gengar"],
]) {
    for (const level of [50, 100]) for (const crit of [false, true]) {
        const burn = species === "Snorlax" && level === 50;
        const a = new Pokemon(gen, species, {level, status: burn ? "brn" : ""});
        const d = new Pokemon(gen, target, {level});
        const m = new Move(gen, move, {isCrit: crit});
        const physical = m.category === "Physical";
        const chart = gen.types.get(m.type.toLowerCase()).effectiveness;
        const eff = d.types.reduce((p, t) => p * chart[t], 100);
        const result = calculate(gen, a, d, m).damage;
        console.log([level, m.bp, a.stats[physical ? "atk" : "spa"], d.stats[physical ? "def" : "spd"],
            a.types.includes(m.type) ? 150 : 100, eff, +burn, +crit,
            ...(result === 0 ? Array(16).fill(0) : result)].join(" "));
    }
}
