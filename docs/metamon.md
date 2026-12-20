# Metamon sample audit

The pinned data and model revisions, license constraints, sample construction,
checksums and configuration are recorded in [the evaluation record](intelligence-loop.md).
The sample is a bounded, nonrepresentative prefix and is not qualified for training.

Inspect the decompressed concatenated JSON objects without loading the model:

```sh
lz4 -dc /Users/josh/repos/porygon/.local-results/metamon/gen9ou-sample.lz4 | python3 tools/metamon_sample.py
python3 -m unittest discover -s tools -p 'test_metamon_sample.py'
```

All 32 objects have equal numbers of states and labels: 1,159 pairs. Each
state has the same 17 top-level field names, including `available_switches`,
`forced_switch`, `can_tera`, both active Pokémon and both previous moves.
There is no serialized legal-action mask. Labels range from -1 to 12. Of 135
labels of -1, 32 coincide with a terminal state and 103 do not; none coincide
with a forced switch. Thus -1 cannot be discarded as merely terminal based on
this sample. This count does not establish its meaning or whether other labels
are legal.

Player Pokémon fields include private-looking set information; opponent fields
also include item, ability, Tera type and moves. Their presence alone cannot
establish whether each value was known at that point. The sample does not carry
an event history sufficient here to verify revelations against the original
replay. Before use, compare each state against the pinned parser and original
replay in temporal order, and validate the pinned action mapping and legal mask
against the decision request. The Minikazam configuration names the PAC
opponent-move observation space, default action space and v1 tokenizer, but
matching field names do not prove compatible token IDs, tensor shapes or model
behavior. The checkpoint remains unexecuted and must not be unpickled as part
of this inspection. Model compatibility and observation isolation remain open.
