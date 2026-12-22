# Metamon sample audit

The pinned data and model revisions, license constraints, sample construction,
checksums and configuration are recorded in [the evaluation record](intelligence-loop.md).
The sample is a bounded, nonrepresentative prefix and is not qualified for training.

Inspect the decompressed concatenated JSON objects without loading the model:

```sh
lz4 -dc sample.lz4 | python3 tools/metamon_sample.py
python3 -m unittest discover -s tools -p 'test_metamon_sample.py'
```

All 32 objects have equal numbers of states and labels: 1,159 pairs. Each
state has the same 17 top-level field names, including `available_switches`,
`forced_switch`, `can_tera`, both active Pokémon and both previous moves.
There is no serialized legal-action mask. Labels range from -1 to 12. Of 135
labels of -1, 32 coincide with a terminal state and 103 do not; none coincide
with a forced switch. The bounded LZ4 sample used here has SHA-256
`6020efcde8ffccf4e5272f7e8ba1cb664faa221d1e932f0abe12cf74f66cee66`.

The pinned [action conversion](https://github.com/UT-Austin-RPL/metamon/blob/0a00a759c9a4382a2877088d828302ec294a05a5/metamon/interface.py#L648-L707)
maps a missing action or an unrevealed move following a visible Tera
animation to −1. The [dataset reader](https://github.com/UT-Austin-RPL/metamon/blob/0a00a759c9a4382a2877088d828302ec294a05a5/metamon/data/parsed_replay_dset.py#L479-L493)
excludes the last action and tracks missingness separately. Keep the
103 missing live decisions out of supervised action targets. The sample
alone cannot distinguish which reason applied to each missing action.

The audit reconstructs the parser's candidate mask from list lengths
and flags. Ordinary moves occupy 0–3, switches or revival targets 4–8
and Tera moves 9–12. Forced switches exclude both move groups. Recharge,
Struggle and Fight use slot zero in the conversion. All 1024 observed
nonterminal actions belonged to the candidate mask. This check does
not establish slot identity or enforce PP, trapping, locks or other
request-specific restrictions. Keep the original-request gate open.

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
