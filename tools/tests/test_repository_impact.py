"""Conservative affected-proof planning: no unsafe skip, no CI dispatch."""
import unittest
from unittest.mock import patch
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
from repository_impact import plan_impacted, verify_impact  # noqa: E402
from repository_dependencies import SourceGraphCapacityExceeded  # noqa: E402

FRONT = "EngineData/Frontend/RustApp/"
WORKER = "EngineData/Backend/LocalWorker/WorkerRuntime/"


class ImpactPlanningTests(unittest.TestCase):
    def test_current_impact_contract(self):
        self.assertEqual(verify_impact(), [])

    def test_governance_only_does_not_require_runtime_proof(self):
        plan = plan_impacted(["docs/knowledge/flow.md"])
        self.assertEqual(plan["domains"], ["repository"])
        self.assertEqual(plan["manualWorkflowCandidates"], ["repository-verify.yml"])
        self.assertFalse(plan["ciTriggered"])

    def test_registered_ipc_boundary_routes_to_both_sides_and_existing_tests(self):
        plan = plan_impacted([FRONT + "src-tauri/src/commands/registry.rs"])
        self.assertIn("tauri-command-bridge", plan["paths"][0]["interopContracts"])
        self.assertTrue({"frontend", "rust"}.issubset(plan["domains"]))
        self.assertIn("validate:bridge-contract", plan["existingFrontendValidators"])
        self.assertIn("code-health.yml", plan["manualWorkflowCandidates"])

    def test_native_inference_status_contract_does_not_skip_frontend_or_rust(self):
        plan = plan_impacted([FRONT + "src-tauri/src/commands/helper_bridge_runtime.rs"])
        self.assertIn("native-helper-task-and-status", plan["paths"][0]["interopContracts"])
        self.assertTrue({"frontend", "rust"}.issubset(plan["domains"]))
        self.assertTrue(any(path.endswith("worker_status_protocol_contract.test.ts") for path in plan["knownRegressionTests"]))
        self.assertEqual(plan["proof"], "PLANNING_ONLY_NOT_EXECUTED")

    def test_rust_source_reaches_downstream_meeting_and_module_consumers(self):
        plan = plan_impacted([FRONT + "src-tauri/src/engine/runtime_state.rs"])
        consumers = plan["sourceDependencyGraph"]["affectedSourceConsumers"]
        self.assertIn(FRONT + "src-tauri/src/commands/meeting_session.rs", consumers)
        self.assertFalse(plan["sourceDependencyGraph"]["fullClosureProven"])
        self.assertEqual(plan["proof"], "PLANNING_ONLY_NOT_EXECUTED")

    def test_application_bridge_changes_include_transitive_frontend_consumers(self):
        plan = plan_impacted([FRONT + "src/app/bridge/applicationRuntimeApi.ts"])
        self.assertIn(
            FRONT + "src/app/runtime/applicationController.ts",
            plan["sourceDependencyGraph"]["affectedSourceConsumers"],
        )
        self.assertEqual(plan["dependencyCoverage"], "CONSERVATIVE")
        self.assertTrue(plan["unprovenClosures"])
        self.assertIn("code-health.yml", plan["manualWorkflowCandidates"])
        self.assertFalse(plan["ciTriggered"])

    def test_developer_acquisition_import_graph_reaches_known_callers(self):
        plan = plan_impacted([WORKER + "prepare_model_assets_core.py"])
        self.assertIn(WORKER + "prepare_model_assets.py",
                      plan["sourceDependencyGraph"]["affectedSourceConsumers"])
        self.assertIn("python", plan["domains"])
        self.assertFalse(plan["sourceDependencyGraph"]["fullClosureProven"])

    def test_document_only_change_does_not_parse_source_graph(self):
        plan = plan_impacted(["docs/knowledge/flow.md"])
        self.assertIsNone(plan["sourceDependencyGraph"])
        self.assertEqual(plan["manualWorkflowCandidates"], ["repository-verify.yml"])

    def test_unregistered_source_cannot_claim_complete_dependency_closure(self):
        plan = plan_impacted([FRONT + "src/app/runtime/translationOverlayState.ts"])
        self.assertTrue(plan["reviewRequired"])
        self.assertEqual(plan["dependencyCoverage"], "CONSERVATIVE")
        self.assertIn("frontend", plan["domains"])

    def test_native_cuda_source_requires_shared_model_and_integration_review(self):
        plan = plan_impacted(["EngineData/Backend/NativeCuda/inference.cpp"])
        self.assertTrue(plan["reviewRequired"])
        self.assertTrue({"repository", "frontend", "rust", "release", "translation-quality", "asr-quality", "tts-quality", "quality-readiness"}.issubset(plan["domains"]))
        self.assertTrue(any(path.endswith("worker_request_metadata_contract.test.ts") for path in plan["knownRegressionTests"]))
        self.assertFalse(plan["ciTriggered"])

    def test_unknown_source_escalates_to_full_review(self):
        plan = plan_impacted(["NewProductionDomain/kernel.rs"])
        self.assertTrue(plan["reviewRequired"])
        self.assertTrue({"frontend", "rust", "python", "release", "repository"}.issubset(plan["domains"]))

    def test_analysis_capacity_is_explicit_unknown_not_bad_source(self):
        changed = FRONT + "src/app/bridge/applicationRuntimeApi.ts"
        with patch("repository_impact.build_source_graph",
                   side_effect=SourceGraphCapacityExceeded("bounded source-read capacity")):
            plan = plan_impacted([changed])
        self.assertTrue(plan["reviewRequired"])
        self.assertEqual(plan["sourceAnalysisStatus"], "UNKNOWN_CAPACITY")
        self.assertEqual(plan["dependencyCoverage"], "UNKNOWN_CAPACITY")
        self.assertIsNone(plan["sourceDependencyGraph"])
        self.assertIn(changed, plan["unprovenClosures"])
        self.assertIn("bounded source-read capacity", plan["capacityWarnings"])
        self.assertFalse(plan["ciTriggered"])

    def test_reference_scan_capacity_is_not_mistaken_for_clean_test_coverage(self):
        changed = FRONT + "src/app/bridge/applicationRuntimeApi.ts"
        with patch("repository_impact._literal_test_edges",
                   side_effect=SourceGraphCapacityExceeded("bounded test-reference scan")):
            plan = plan_impacted([changed])
        self.assertTrue(plan["reviewRequired"])
        self.assertEqual(plan["sourceAnalysisStatus"], "UNKNOWN_CAPACITY")
        self.assertIn("bounded test-reference scan", plan["capacityWarnings"])
        self.assertFalse(plan["ciTriggered"])

    def test_affected_traversal_capacity_keeps_changes_unproven(self):
        changed = FRONT + "src/app/bridge/applicationRuntimeApi.ts"
        with patch("repository_impact.affected_consumers",
                   side_effect=SourceGraphCapacityExceeded("bounded reverse-import traversal")):
            plan = plan_impacted([changed])
        self.assertEqual(plan["sourceAnalysisStatus"], "UNKNOWN_CAPACITY")
        self.assertTrue(plan["reviewRequired"])
        self.assertIn(changed, plan["unprovenClosures"])
        self.assertIn(changed + ": bounded reverse-import traversal", plan["capacityWarnings"])

    def test_deleted_source_module_remains_reviewable_not_a_planner_crash(self):
        missing = FRONT + "src/components/layout/DeletedView.svelte"
        plan = plan_impacted([missing])
        self.assertTrue(plan["reviewRequired"])
        self.assertIn(missing, plan["unprovenClosures"])
        self.assertEqual(plan["paths"][0]["affectedSourceConsumers"], [])
        self.assertFalse(plan["ciTriggered"])

    def test_input_does_not_allow_path_escape_or_aliases(self):
        for bad in ("../secret", "/etc/passwd", "docs/../../AGENTS.md", r"docs\README.md", "", "docs/a//b"):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                plan_impacted([bad])

    def test_duplicate_paths_and_order_are_deterministic(self):
        a = plan_impacted(["docs/knowledge/flow.md", "AGENTS.md"])
        b = plan_impacted(["AGENTS.md", "docs/knowledge/flow.md", "AGENTS.md"])
        self.assertEqual(a, b)


if __name__ == "__main__":
    unittest.main()
