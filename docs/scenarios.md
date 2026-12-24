# Scenario coverage

Every case the brief asked about, and where it is covered. "Upstream" names the
test in Parano1d that already covers or defines the behaviour. "Not covered" is
stated, not implied.

## Catalog

| Scenario | Suite | Checks | Upstream |
| --- | --- | --- | --- |
| `valid-contract` | core | A valid contract passes every official step | `noid_pruv/src/tests.rs: budget_compiles_to_existing_abi_and_canonical_definition` |
| `syntax-error` | core | Broken syntax is rejected | `noid_pruv/src/tests.rs: resource_type_and_syntax_errors_are_reported` |
| `missing-parameter` | core | A missing parameter is rejected | `noid_pruv/src/tests.rs: parameters_are_exact_typed_and_complete` |
| `numeric-parameter` | core | A JSON number is rejected for u64 | `noid_pruv/src/tests.rs: parameters_are_exact_typed_and_complete` |
| `incomplete-policy` | core | An unstated permission is rejected | `noid_pruv/src/tests.rs: policy_never_invents_permissions_or_addresses` |
| `instruction-limit` | core | A program over 16 instructions is rejected | `noid_pruv/src/tests.rs: exact_instruction_limit_and_empty_program_are_usable` |
| `register-limit` | core | A third state variable is rejected | `noid_pruv/src/tests.rs: resource_type_and_syntax_errors_are_reported` |
| `constant-overflow` | core | Overflow in a constant is rejected | `noid_pruv/src/tests.rs: resource_type_and_syntax_errors_are_reported` |
| `false-postcondition` | core | A false postcondition does not verify | `noid_pruv/src/tests.rs: universal_postconditions_accept_and_reject_real_solver_queries` |
| `infeasible-program` | core | A program that can never succeed does not verify | `noid_pruv/src/tests.rs: universal_postconditions_accept_and_reject_real_solver_queries` |
| `solver-missing` | core | A missing solver is not a pass | `noid_pruv/tests/cli.rs: cli_rejects_invalid_inputs_without_creating_artifacts` |
| `solver-inconclusive` | core | An inconclusive solver is not a pass | `noid_pruv/src/tests.rs: solver_errors_partial_answers_and_timeouts_fail_closed` |
| `solver-error` | core | A crashing solver is not a pass | `noid_pruv/src/tests.rs: solver_errors_partial_answers_and_timeouts_fail_closed` |
| `existing-output` | core | Existing output is never replaced | `noid_pruv/tests/cli.rs: cli_checks_builds_exports_and_preserves_existing_outputs` |
| `native-arithmetic` | upstream | Overflow and underflow reject the call | `noid_tx/src/experimental_object/integer_program.rs: arithmetic_is_integer_and_fails_closed_at_u64_boundaries` |
| `native-authority-and-slot` | upstream | Wrong authority, slot or creation ID is refused | `noid_mempool/tests/contracts.rs: authorizations_remain_bound_to_the_current_controller_and_slot_incarnation` |
| `native-stale-successor` | upstream | An authorized call cannot be retargeted | `noid_mempool/tests/contracts.rs: recurring_successor_cannot_be_retargeted_after_authorization` |
| `native-spending-limits` | upstream | Payout, recipient, fee, reserve and early close | `noid_tx/tests/object_applications.rs: spending_key_obeys_reserve_recipient_and_payment_limit_and_cannot_close` |
| `native-budget-successor` | upstream | Valid payouts update the successor | `noid_tx/tests/object_applications.rs: period_budget_counts_fees_and_cannot_be_reset_by_another_call` |
| `native-deadline` | upstream | The deadline switches authority and recipient | `noid_tx/tests/experimental_object.rs: continuing_and_terminal_match_deadline_boundary` |
| `native-receipt-binding` | upstream | A contract receipt binds its evidence | `noid_block/src/contract_receipt.rs: receipt_binds_the_opening_body_position_and_merkle_path` |
| `live-contract-lifecycle` | live | Funding, calls, recovery, pruning and restart | `scripts/live_pruv_contract_scenario.py` |
| `live-reviewed-cli-call` | live | Stale review rejection and reviewed calls | `scripts/live_pruv_cli_scenario.py` |

`core` tests this tool's handling of the official compiler and verifier.
`upstream` runs Parano1d's own tests. `live` only reports missing prerequisites.

## Cases from the brief

| Case | Status |
| --- | --- |
| Valid source, valid postcondition | `valid-contract` |
| Invalid syntax or parameters | `syntax-error`, `missing-parameter`, `numeric-parameter`, `incomplete-policy` |
| Instruction and register limits | `instruction-limit`, `register-limit` |
| False postcondition, infeasible program | `false-postcondition`, `infeasible-program` |
| Z3 missing, error, timeout | `solver-missing`, `solver-error`, `solver-inconclusive`. Stand-ins replace Z3 for the last two |
| Arithmetic overflow and underflow | `constant-overflow`, `native-arithmetic` |
| Wrong authority, slot or creation ID | `native-authority-and-slot` |
| Payout ceiling, recipient, fee ceiling, early close | `native-spending-limits` |
| Valid payout and successor | `native-budget-successor` |
| Deadline recovery | `native-deadline` for the rule. The live lifecycle is not covered |
| Receipt verification | `native-receipt-binding`. Export and import through RPC are not covered |
| Stale review | Not covered. Only upstream's live CLI script tests it; `native-stale-successor` is a related native rule |
| Receipt after pruning and restart | Not covered. Needs the live fixture |
