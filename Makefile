export DOTNET_ROOT := $(dir $(realpath $(shell command -v dotnet)))
export PATH := $(DOTNET_ROOT):$(PATH)

.PHONY: verify verify-gate-run verify-gates verify-scan-gates verify-static-gates verify-test-gates verify-dotnet-gates verify-device verify-web verify-net verify-unsafe verify-samples verify-benchmark verify-perf test test-steps lint typecheck policy-validate bypass-audit banned-constructs comment-audit secret-scan deps runtime-build dotnet-build dotnet-format dotnet-test dotnet-test-run zone-gate size-gate editor-shell-run

VERIFY_BUDGET_SECONDS := 124
DOTNET_SHARD_TIMEOUT_SECONDS := 110
SUITE_BUDGET_SECONDS := 61
VERIFY_CONTENTION_FILE := $(CURDIR)/target/verify-contention.json
DOTNET_BUILD_COMMAND := dotnet build bridge/Unitas.sln --configuration Release
EDITOR_TEST_BINARY := editor/Unitas.Editor.Tests/bin/Release/net8.0/Unitas.Editor.Tests.dll
EDITOR_TEST_BUNDLE := $(CURDIR)/target/editor-test-bundle
EDITOR_TEST_PROJECT := $(CURDIR)/samples/marble-rush
# The .NET lane runs its shards as separate processes. The fan-out bounds how
# many of them run at once, because a starved shard cannot answer inside its
# runner limit even when the host is quiet: the lane also holds a cargo
# clippy, two cargo builds and a dotnet build. A wider fan-out oversubscribes
# the host and every shard pays for it.
EDITOR_TEST_SHARD_FANOUT := 6
BRIDGE_TEST_SHARD_COUNT := 12
BRIDGE_TEST_SHARDS := 1 2 3 4 5 6 7 8 9 10 11 12
BRIDGE_TEST_SHARD_FANOUT := 3
DOTNET_TEST_NATIVE_DIR := $(CURDIR)/.cache/unitas/gate-native
DOTNET_TEST_NATIVE_LIB := $(DOTNET_TEST_NATIVE_DIR)/libunitas_runtime.dylib
DOTNET_TEST_EDITOR_ABI_LIB := $(DOTNET_TEST_NATIVE_DIR)/libunitas_editor_abi.dylib
CLIPPY_TARGET_DIR := $(CURDIR)/target/clippy
EDITOR_TEST_SHARDS := AuditTests,BuildToolsTests,BuiltinDefaultsTests,ChangeReviewTests,ChangeReviewToolSurfaceTests,ChangeSetRestoreTests,ReviewPolicyToolsTests,ClockTests,HeadlessCliTests,KnowledgeResourceTests,NativeToolBridgeTests,OperationStoreTests,OperationToolsTests,PersonRequestStoreTests,RegistryTests,ControlToolSeamTests,ControlToolArgumentTests,ScopeTests,SessionTests,ShellWorkspaceTests,ShellPlayTests,ShellSceneBindingTests,UntrustedContentTests \
	ExecuteMethodToolsTests \
	DiagnosticsToolsTests \
	HttpTransportTests,LogsReadTests \
	ScenarioToolsTests \
	ScenarioIsolationTests \
	StdioTransportTests \
	PlaySessionLifecycleTests \
	PlayWorkerCrashTests \
	PlayStateCompilationTests,PlayToolsTests \
	ProfilerToolsTests \
	PlayLiveCaptureTests,PlayPersonOnlyGrantTests,PlayRuntimeDisposalTests,PersonOnlyRequestTests \
	AuthoringToolsTests,AssetToolsTests,ScriptAuthoringToolsTests,ScriptQueryToolsTests,PrefabToolsTests \
	DebugToolsTests,DebugSessionTests \
	EditTaskWorkerTests \
	NavigationToolsTests,ParticleToolsTests,TerrainToolsTests \
	SceneTests,UndoHistoryTests,SceneToolsTests

verify:
	@export UNITAS_GATE_ROOT_PID=$$PPID; \
	python3 tools/verify.py gate-slot -- $(MAKE) --no-print-directory verify-gate-run

verify-gate-run:
	@export UNITAS_GATE_ROOT_PID=$${UNITAS_GATE_ROOT_PID:-$$PPID}; \
	attempt=1; \
	while true; do \
	mkdir -p "$(CURDIR)/target"; rm -f "$(VERIFY_CONTENTION_FILE)"; \
	start=$$(date +%s); \
	python3 tools/verify.py contention sample "$(VERIFY_CONTENTION_FILE)" & cs=$$!; \
	$(MAKE) --no-print-directory verify-scan-gates & p1=$$!; \
	$(MAKE) --no-print-directory verify-static-gates & p2=$$!; \
	$(MAKE) --no-print-directory verify-test-gates & p3=$$!; \
	$(MAKE) --no-print-directory verify-dotnet-gates & p4=$$!; \
	rc=0; wait $$p1 || rc=1; wait $$p2 || rc=1; wait $$p3 || rc=1; wait $$p4 || rc=1; \
	kill $$cs 2>/dev/null; wait $$cs 2>/dev/null; \
	if [ $$rc -ne 0 ]; then echo "verify failed (enforced limit $(VERIFY_BUDGET_SECONDS)s)"; exit 1; fi; \
	now=$$(date +%s); elapsed=$$(( now - start )); \
	if python3 tools/verify.py contention check "$(VERIFY_CONTENTION_FILE)" $$elapsed $(VERIFY_BUDGET_SECONDS); then \
	echo "all gates passed in $$elapsed s (fixed budget $(VERIFY_BUDGET_SECONDS)s)"; exit 0; \
	fi; \
	if [ $$attempt -ge 2 ]; then echo "verify exceeded the $(VERIFY_BUDGET_SECONDS)s enforced limit"; exit 1; fi; \
	echo "verify is re-run once with the same $(VERIFY_BUDGET_SECONDS)s budget"; \
	attempt=$$((attempt + 1)); \
	done

verify-scan-gates:
	@rc=0; \
	$(MAKE) --no-print-directory policy-validate & p1=$$!; \
	$(MAKE) --no-print-directory bypass-audit & p2=$$!; \
	$(MAKE) --no-print-directory zone-gate & p3=$$!; \
	$(MAKE) --no-print-directory banned-constructs & p4=$$!; \
	$(MAKE) --no-print-directory comment-audit & p5=$$!; \
	$(MAKE) --no-print-directory deps & p6=$$!; \
	$(MAKE) --no-print-directory secret-scan & p7=$$!; \
	$(MAKE) --no-print-directory size-gate & p8=$$!; \
	wait $$p1 || rc=1; wait $$p2 || rc=1; wait $$p3 || rc=1; wait $$p4 || rc=1; \
	wait $$p5 || rc=1; wait $$p6 || rc=1; wait $$p7 || rc=1; wait $$p8 || rc=1; \
	exit $$rc

verify-static-gates:
	@rc=0; \
	python3 tools/verify.py timed lint $(VERIFY_BUDGET_SECONDS) ruff check . & p1=$$!; \
	python3 tools/verify.py timed format $(VERIFY_BUDGET_SECONDS) ruff format --check . & p2=$$!; \
	python3 tools/verify.py timed fmt-rs $(VERIFY_BUDGET_SECONDS) cargo fmt --all -- --check & p3=$$!; \
	python3 tools/verify.py timed clippy $(VERIFY_BUDGET_SECONDS) cargo clippy --workspace --all-targets --target-dir "$(CLIPPY_TARGET_DIR)" -- -D warnings & p4=$$!; \
	python3 tools/verify.py timed typecheck $(VERIFY_BUDGET_SECONDS) mypy & p5=$$!; \
	python3 tools/verify.py timed dotnet-format $(VERIFY_BUDGET_SECONDS) python3 tools/verify.py dotnet-format & p6=$$!; \
	wait $$p1 || rc=1; wait $$p2 || rc=1; wait $$p3 || rc=1; \
	wait $$p4 || rc=1; wait $$p5 || rc=1; wait $$p6 || rc=1; \
	exit $$rc

verify-test-gates:
	@export UNITAS_GATE_ROOT_PID=$${UNITAS_GATE_ROOT_PID:-$$PPID}; rc=0; \
	python3 tools/verify.py timed test $(SUITE_BUDGET_SECONDS) python3 tools/verify.py pytest & p1=$$!; \
	python3 tools/verify.py timed cargo-test-compile $(VERIFY_BUDGET_SECONDS) python3 tools/verify.py cargo-test-compile || rc=1; \
	wait $$p1 || rc=1; \
	if [ $$rc -eq 0 ]; then python3 tools/verify.py timed test-rs $(SUITE_BUDGET_SECONDS) python3 tools/verify.py cargo-test || rc=1; fi; \
	exit $$rc

verify-dotnet-gates:
	@rc=0; \
	$(MAKE) --no-print-directory runtime-build & pr=$$!; \
	python3 tools/verify.py timed dotnet-build $(VERIFY_BUDGET_SECONDS) $(DOTNET_BUILD_COMMAND) || rc=1; \
	wait $$pr || rc=1; \
	if [ $$rc -eq 0 ]; then $(MAKE) --no-print-directory dotnet-test-run || rc=1; fi; \
	exit $$rc

test:
	@echo "suite enforced limit: $(SUITE_BUDGET_SECONDS)s (suite_enforced_limit)"
	@export UNITAS_GATE_ROOT_PID=$${UNITAS_GATE_ROOT_PID:-$$PPID}; \
	python3 tools/verify.py timed test-suite $(SUITE_BUDGET_SECONDS) $(MAKE) --no-print-directory test-steps

test-steps:
	@export UNITAS_GATE_ROOT_PID=$${UNITAS_GATE_ROOT_PID:-$$PPID}; \
	python3 tools/verify.py timed test $(SUITE_BUDGET_SECONDS) python3 tools/verify.py pytest & p1=$$!; \
	rc=0; python3 tools/verify.py timed cargo-test-compile $(VERIFY_BUDGET_SECONDS) python3 tools/verify.py cargo-test-compile || rc=1; \
	if [ $$rc -eq 0 ]; then python3 tools/verify.py timed test-rs $(SUITE_BUDGET_SECONDS) python3 tools/verify.py cargo-test || rc=1; fi; \
	wait $$p1 || rc=1; exit $$rc

lint:
	@python3 tools/verify.py timed lint $(VERIFY_BUDGET_SECONDS) ruff check .
	@python3 tools/verify.py timed format $(VERIFY_BUDGET_SECONDS) ruff format --check .
	@python3 tools/verify.py timed fmt-rs $(VERIFY_BUDGET_SECONDS) cargo fmt --all -- --check
	@python3 tools/verify.py timed clippy $(VERIFY_BUDGET_SECONDS) cargo clippy --workspace --all-targets --target-dir "$(CLIPPY_TARGET_DIR)" -- -D warnings
	@$(MAKE) --no-print-directory dotnet-format

typecheck:
	@python3 tools/verify.py timed typecheck $(VERIFY_BUDGET_SECONDS) mypy
	@python3 tools/verify.py timed typecheck-rs $(VERIFY_BUDGET_SECONDS) cargo check --workspace --all-targets
	@$(MAKE) --no-print-directory dotnet-build

policy-validate:
	@python3 tools/verify.py timed policy $(VERIFY_BUDGET_SECONDS) python3 tools/verify.py policy

bypass-audit:
	@python3 tools/verify.py timed bypass $(VERIFY_BUDGET_SECONDS) python3 tools/verify.py bypass

banned-constructs:
	@python3 tools/verify.py timed banned $(VERIFY_BUDGET_SECONDS) python3 tools/verify.py banned

zone-gate:
	@python3 tools/verify.py timed zones $(VERIFY_BUDGET_SECONDS) python3 tools/verify.py zones

comment-audit:
	@python3 tools/verify.py timed comments $(VERIFY_BUDGET_SECONDS) python3 tools/verify.py comments

size-gate:
	@python3 tools/verify.py timed size $(VERIFY_BUDGET_SECONDS) python3 tools/verify.py size

secret-scan:
	@python3 tools/verify.py timed secret $(VERIFY_BUDGET_SECONDS) python3 tools/verify.py secret

deps:
	@python3 tools/verify.py timed deps $(VERIFY_BUDGET_SECONDS) python3 tools/verify.py deps

runtime-build:
	@python3 tools/verify.py timed runtime-build $(VERIFY_BUDGET_SECONDS) cargo build -p unitas-runtime -p unitas-editor-abi -p unitas-build

dotnet-build: runtime-build
	@python3 tools/verify.py timed dotnet-build $(VERIFY_BUDGET_SECONDS) $(DOTNET_BUILD_COMMAND)

dotnet-restore:
	@dotnet restore bridge/Unitas.sln

dotnet-format:
	@python3 tools/verify.py timed dotnet-format $(VERIFY_BUDGET_SECONDS) python3 tools/verify.py dotnet-format

dotnet-test: runtime-build
	@$(MAKE) --no-print-directory dotnet-test-run

dotnet-test-run:
	@mkdir -p "$(DOTNET_TEST_NATIVE_DIR)"
	@python3 tools/verify.py install-native "$(CURDIR)/target/debug/libunitas_runtime.dylib" "$(DOTNET_TEST_NATIVE_LIB)"
	@python3 tools/verify.py install-native "$(CURDIR)/target/debug/libunitas_editor_abi.dylib" "$(DOTNET_TEST_EDITOR_ABI_LIB)"
	@rc=0; staging=""; \
	if [ ! -f "$(EDITOR_TEST_BUNDLE)/bundle.manifest" ] || [ "$(CURDIR)/target/debug/unitas-player" -nt "$(EDITOR_TEST_BUNDLE)/bundle.manifest" ] || [ -n "$$(find samples/marble-rush/Assets bridge/Unitas.PlayerHost/bin/Release/net8.0 -type f -newer "$(EDITOR_TEST_BUNDLE)/bundle.manifest" -print -quit 2>/dev/null)" ]; then \
		rm -rf "$(EDITOR_TEST_BUNDLE)"; \
		python3 tools/verify.py timed dotnet-stage $(VERIFY_BUDGET_SECONDS) "$(CURDIR)/target/debug/unitas-player" --project "$(EDITOR_TEST_PROJECT)" --stage "$(EDITOR_TEST_BUNDLE)" > /dev/null & staging=$$!; \
	fi; \
	if [ -n "$$staging" ]; then wait $$staging || rc=1; fi; \
	( python3 tools/verify.py timed dotnet-test $(VERIFY_BUDGET_SECONDS) $(MAKE) --no-print-directory bridge-test-shards ) & p1=$$!; \
	( python3 tools/verify.py run-once dotnet-test-playerhost $(DOTNET_SHARD_TIMEOUT_SECONDS) env "UNITAS_RUNTIME_LIBRARY=$(DOTNET_TEST_NATIVE_LIB)" bridge/Unitas.PlayerHost.Tests/bin/Release/net8.0/Unitas.PlayerHost.Tests ) & p2=$$!; \
	( python3 tools/verify.py run-once dotnet-test-webhost $(DOTNET_SHARD_TIMEOUT_SECONDS) env "UNITAS_RUNTIME_LIBRARY=$(DOTNET_TEST_NATIVE_LIB)" "UNITAS_PLAYER_BUNDLE_DIR=$(EDITOR_TEST_BUNDLE)" bridge/Unitas.PlayerHost.Web.Tests/bin/Release/net8.0/Unitas.PlayerHost.Web.Tests ) & p3=$$!; \
	( python3 tools/verify.py timed dotnet-test-editor $(VERIFY_BUDGET_SECONDS) $(MAKE) --no-print-directory editor-test-shards ) & p4=$$!; \
	wait $$p1 || rc=1; wait $$p2 || rc=1; wait $$p3 || rc=1; wait $$p4 || rc=1; \
	exit $$rc

bridge-test-shards:
	@export UNITAS_GATE_ROOT_PID=$${UNITAS_GATE_ROOT_PID:-$$PPID}; rc=0; pids=""; running=0; \
	for shard in $(BRIDGE_TEST_SHARDS); do \
		python3 tools/verify.py run-once dotnet-test-bridge-shard$$shard $(DOTNET_SHARD_TIMEOUT_SECONDS) env "UNITAS_RUNTIME_LIBRARY=$(DOTNET_TEST_NATIVE_LIB)" bridge/Unitas.Bridge.Tests/bin/Release/net8.0/Unitas.Bridge.Tests --shard $$shard/$(BRIDGE_TEST_SHARD_COUNT) & pids="$$pids $$!"; \
		running=$$((running+1)); \
		if [ $$running -ge $(BRIDGE_TEST_SHARD_FANOUT) ]; then \
			for pid in $$pids; do wait $$pid || rc=1; done; pids=""; running=0; \
		fi; \
	done; \
	for pid in $$pids; do wait $$pid || rc=1; done; \
	exit $$rc

editor-test-shards:
	@export UNITAS_GATE_ROOT_PID=$${UNITAS_GATE_ROOT_PID:-$$PPID}; rc=0; \
	python3 tools/verify.py run-once dotnet-test-editor-ScenarioToolsTests $(DOTNET_SHARD_TIMEOUT_SECONDS) env UNITAS_PLAYER_BUNDLE_DIR="$(EDITOR_TEST_BUNDLE)" UNITAS_RUNTIME_LIBRARY="$(DOTNET_TEST_NATIVE_LIB)" UNITAS_EDITOR_ABI_LIBRARY="$(DOTNET_TEST_EDITOR_ABI_LIB)" dotnet $(EDITOR_TEST_BINARY) ScenarioToolsTests & ps=$$!; \
	python3 tools/verify.py run-once dotnet-test-editor-StdioTransportTests $(DOTNET_SHARD_TIMEOUT_SECONDS) env UNITAS_PLAYER_BUNDLE_DIR="$(EDITOR_TEST_BUNDLE)" UNITAS_RUNTIME_LIBRARY="$(DOTNET_TEST_NATIVE_LIB)" UNITAS_EDITOR_ABI_LIBRARY="$(DOTNET_TEST_EDITOR_ABI_LIB)" dotnet $(EDITOR_TEST_BINARY) StdioTransportTests || rc=1; \
	pids="$$ps"; running=1; \
	for shard in $(EDITOR_TEST_SHARDS); do \
		[ "$$shard" = "StdioTransportTests" ] && continue; \
		[ "$$shard" = "ScenarioToolsTests" ] && continue; \
		python3 tools/verify.py run-once dotnet-test-editor-$$shard $(DOTNET_SHARD_TIMEOUT_SECONDS) env UNITAS_PLAYER_BUNDLE_DIR="$(EDITOR_TEST_BUNDLE)" UNITAS_RUNTIME_LIBRARY="$(DOTNET_TEST_NATIVE_LIB)" UNITAS_EDITOR_ABI_LIBRARY="$(DOTNET_TEST_EDITOR_ABI_LIB)" dotnet $(EDITOR_TEST_BINARY) $$shard & pids="$$pids $$!"; \
		running=$$((running+1)); \
		if [ $$running -ge $(EDITOR_TEST_SHARD_FANOUT) ]; then \
			for pid in $$pids; do wait $$pid || rc=1; done; pids=""; running=0; \
		fi; \
	done; \
	for pid in $$pids; do wait $$pid || rc=1; done; \
	exit $$rc

editor-shell-run: dotnet-build
	@UNITAS_RUNTIME_LIBRARY="$(CURDIR)/target/debug/libunitas_runtime.dylib" UNITAS_EDITOR_ABI_LIBRARY="$(CURDIR)/target/debug/libunitas_editor_abi.dylib" dotnet editor/Unitas.Editor/bin/Release/net8.0/Unitas.Editor.dll --shell --project "$(CURDIR)/samples/marble-rush"

verify-unsafe:
	@echo "owner: editor and engine proof"
	@echo "trigger: every change that touches a registered unsafe zone"
	@echo "lane: make verify-unsafe (non-default)"
	@echo "evidence: per-stage exit statuses below; sanitizer, Loom, fuzz, and Kani stages are declared but not yet wired"
	@echo "review: at every change that touches a zone, by an agent other than its author"
	@if cargo +nightly miri --version >/dev/null 2>&1; then \
		echo "stage miri: cargo +nightly miri test -p unitas-editor-abi"; \
		cargo +nightly miri test -p unitas-editor-abi; \
	else \
		echo "stage miri: not run (miri toolchain not installed)"; \
	fi
	@echo "stage zone tests: cargo test -p unitas-editor-abi"
	@cargo test -p unitas-editor-abi

verify-device:
	@echo "owner: presentation"
	@echo "trigger: every milestone touching presentation"
	@echo "lane: make verify-device"
	@echo "device-profile compile gate: cargo build -p unitas-build --bin unitas-player --features device"
	@echo "evidence: lane exit status and captured GPU/audio/input artifacts"
	@echo "review: when the player gains a new platform"
	@python3 tools/verify_device.py

verify-web:
	@echo "owner: platforms"
	@echo "trigger: changes to the web bootstrap, web packaging, or the wasm runtime surface"
	@echo "lane: make verify-web (non-default)"
	@echo "evidence: the lane report at target/web-lane/report.json, the captured browser console log and screenshot, and the lane exit status"
	@echo "review: when the web player gains managed scripting or rendering"
	@python3 tools/verify_web.py

verify-net: runtime-build
	@echo "owner: platforms"
	@echo "trigger: changes to the netcode, the transport, or the C# network surface"
	@echo "lane: make verify-net (non-default)"
	@echo "evidence: the lane report at target/net-lane/report.json, the participant log output with the tagged simulator alterations, the managed C# network suite result, and the lane exit status"
	@echo "review: when the network surface gains a transport, a session role, or a simulator profile"
	@python3 tools/verify_net.py

verify-perf:
	@echo "owner: content and simulation"
	@echo "trigger: every milestone touching import, scene load, physics, or animation"
	@echo "lane: make verify-perf"
	@echo "evidence: per-measurement OK/FAIL lines with value_ms against ceiling_ms"
	@echo "review: when a perf measurement is added or a ceiling moves"
	@python3 tools/verify_perf.py
verify-samples:
	@echo "owner: editor and engine proof"
	@echo "trigger: changes to bridge script compilation/play pipeline or samples/"
	@echo "lane: make verify-samples"
	@echo "evidence: manifest coverage lines, scenario report JSONs, the packaged-player build report and artifact-identity assertion, the packaged replay verdict, and lane exit status"
	@echo "review: when a second sample game gains real scripts"
	@PYTHONDONTWRITEBYTECODE=1 python3 -B -m tools.verify_samples

verify-benchmark:
	@echo "owner: editor and engine proof"
	@echo "trigger: changes to the editor's MCP tool surface, the agent-authoring benchmark, or the change-review policy"
	@echo "lane: make verify-benchmark"
	@echo "evidence: the lane report at target/benchmark-lane/report.json, its per-criterion OK/FAIL lines, and the lane exit status"
	@echo "review: when the agent-authoring benchmark, its acceptance scenario, or the change-review policy changes"
	@python3 -m tools.verify_benchmark
