TASK = @sh bootstrap/buildlib-tasks tasks/tasks.xsh run

.PHONY: play play-build play-bindings play-check play-conformance play-browser-test

play: play-build
	@exec play/target/release/porygon-play \
		$(if $(SEED),--seed=$(SEED)) $(if $(AGENT),--agent=$(AGENT)) $(if $(BUDGET_MS),--budget-ms=$(BUDGET_MS)) $(if $(FORMAT),--format=$(FORMAT)) $(if $(REGULATION),--regulation=$(REGULATION)) $(if $(TEAM),--team=$(TEAM)) $(ARGS)

play-build play-bindings play-check play-conformance play-browser-test:
	$(TASK) $@
