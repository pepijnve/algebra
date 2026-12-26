# Roadmap after the dependent join spike

This roadmap lists what `DecorrelateDependentJoins` (see [the design](design.md)) would need to cover what [#28313](https://github.com/apache/datafusion/issues/28313) covers, and whether each gap fits its design.
The fuzzer counts come from the fuzzer in jayzhan211's prototype (`dev/decorrelation-poc/fuzz.py`), run with five seeds of 3,000 queries each.
Sizes are estimates, made by comparison with similar code in the spike; none of them is measured.

## Extension or a different strategy?

Closing most of the gap means extending the spike, not changing strategy.
Each gap needs one or more of these:

- another push-down rewrite for an operator;
- another place where the rule creates dependent joins from subqueries;
- another kind of final join.

The node, $D$, the push-down per operator and the predicate pull-up stay as they are.
None of the gaps found so far needs a change to how the rule removes a dependent join.

Two parts of [#28313](https://github.com/apache/datafusion/issues/28313) fall outside that model:

1. **Evaluating a scalar per row at its point of use.**
   [#28313](https://github.com/apache/datafusion/issues/28313) adds a `DependentScalar` logical handoff (`datafusion/expr/src/dependent_scalar.rs`, 395 lines) and physical scheduling of scalar demands (`datafusion/physical-plan/src/scalar_subquery/demand.rs`, 1057 lines).
   With them, a scalar subquery runs only for the rows that reach it.
   That keeps lazy evaluation (`COALESCE`, `CASE`, an aggregate's `FILTER`) and raises a cardinality error only for a row that actually reads the scalar.
   This isn't decorrelation but a fallback that executes the subquery once per row.
   The spike gets the same semantics for `CASE` branches and an aggregate's `FILTER` by restricting $D$ to the rows that evaluate the subquery (guards), and the same approach can extend to `COALESCE` and short-circuit `AND`/`OR`.
   Whether we also want a per-row fallback for what decorrelation can't express is a decision still to make (see "Open decisions" below).
   Which queries [#28313](https://github.com/apache/datafusion/issues/28313) sends through this fallback although it could have decorrelated them hasn't been checked.

2. **Changes to other operators and APIs that some query shapes need.**

   - A breaking API change to `AsOfJoin`: eligibility bounds.
   - Expanding table functions whose arguments read outer columns. On `main`, and in the spike, `generate_series(1, t.x)` in a LATERAL fails during planning: "Argument #2 must be an INTEGER or NULL".
   - SQL reconstruction (`plan_to_sql`) and Protobuf support for the plans [#28313](https://github.com/apache/datafusion/issues/28313) produces.

   None of these is part of a decorrelation strategy. Each would be its own PR, landing before the push-down rewrite that needs it.
   The spike leaves no node of its own in the plan, so the plans it produces should already round-trip wherever `MaterializedCte` does. That hasn't been checked.

## Gaps

| #   | Gap                                                                                  | Evidence                                                                                                                                                                | How it fits the spike                                                                                                                                                                                                             | Size                                      | Depends on                              |
| --- | ------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------- | --------------------------------------- |
| 1   | Subqueries in an aggregate argument                                                  | 571 fuzzer queries; `correlated_scalar_subquery_in_aggregate_argument`                                                                                                  | Create the dependent join on the aggregate's input and replace the subquery with a column, as for a projection                                                                                                                    | small                                     | none                                    |
| 2   | Subqueries in an aggregate `FILTER (WHERE …)`                                        | 738 fuzzer queries; `exists_in_aggregate_filter`                                                                                                                        | As 1, with the `FILTER` condition as the guard, as for a `CASE` branch                                                                                                                                                            | small                                     | 1                                       |
| 3   | Subqueries in `ORDER BY`                                                             | 785 fuzzer queries; `correlated_scalar_subquery_in_order_by`                                                                                                            | Project the subquery's column, sort, and project it away again. The analyzer check in `invariants.rs` rejects these queries before any optimizer rule runs, so `main`'s analyzer has to let them through when the rule is enabled | small, plus a change to `main`'s analyzer | analyzer change                         |
| 4   | Subqueries in a join's `ON`                                                          | `correlated_scalar_subquery_in_join_on`                                                                                                                                 | Inner join: a dependent join over the join's output, then a filter. Outer join: evaluate over the matched pairs, then outer-join back to keep the unmatched rows                                                                  | medium                                    | none                                    |
| 5   | Subqueries in `GROUP BY`, including as a grouping-sets key                           | `outer_column_as_grouping_sets_key`                                                                                                                                     | Create the dependent join on the aggregate's input and group by the new column                                                                                                                                                    | small                                     | 1                                       |
| 6   | Push-down through `Distinct`, `DistinctOn`, `Unnest`, `Values` with outer references | `exists_over_correlated_unnest`                                                                                                                                         | One rewrite each: add the columns of $D$ to the `ON` of `DistinctOn`, pass them through `Unnest`                                                                                                                                  | small each                                | none                                    |
| 7   | Push-down through `RecursiveQuery`                                                   | [#28313](https://github.com/apache/datafusion/issues/28313) (`recursive_step`, 91 lines)                                                                                                                                     | Add $D$ to the static term and carry it through the work table in the recursive term                                                                                                                                              | medium                                    | none                                    |
| 8   | LATERAL table functions with outer arguments                                         | `generate_series(1, t.x)` fails on `main`                                                                                                                               | Push-down through the expanded function                                                                                                                                                                                           | medium                                    | table-function expansion in the planner |
| 9   | LATERAL ASOF joins                                                                   | [#28313](https://github.com/apache/datafusion/issues/28313)                                                                                                                                                                  | A push-down rewrite for `AsOfJoin`                                                                                                                                                                                                | medium                                    | `AsOfJoin` bounds (breaking API change) |
| 10  | Scalar subqueries that can return more than one row per binding                      | 2 "Fails today" cases (`non_aggregated_correlated_scalar_subquery_*`)                                                                                                   | A new final join kind: a single join that raises an error on a second match                                                                                                                                                       | medium, mostly physical                   | open question 3, [#28577](https://github.com/apache/datafusion/issues/28577)                 |
| 11  | Volatile expressions in $R$                                                          | `random()` in a scalar subquery gives the same value to two outer rows with the same binding, both with `off` and with `exclusive`; DuckDB gives each row its own value | When $R$ is volatile, add a row number of $L$ to the bindings, so that $D$ has one row per outer row                                                                                                                              | small                                     | none                                    |
| 12  | Errors in $R$ after the pull-up                                                      | open question 7                                                                                                                                                         | Don't pull up an expression that can raise an error; take the $D$ path for it                                                                                                                                                     | small                                     | decision on open question 7             |
| 13  | Several subqueries over one input                                                    | 1.35 GB for three subqueries over 10M rows, failing at 300 MB                                                                                                           | Before removing anything, find the dependent joins over the same input and compute their domains with one aggregate                                                                                                               | medium to large                           | open question 8                         |
| 14  | Unbounded inputs                                                                     | [#28313](https://github.com/apache/datafusion/issues/28313) rejects an unbounded input to $D$ before execution and has a streaming semi join for equality `EXISTS`                                                           | The pull-up path builds no $D$, so equality `EXISTS` may already stream; that hasn't been checked. The $D$ path needs a boundedness check, which only the physical plan can do                                                    | small to medium                           | none                                    |
| 15  | Memory of a materialized $L$ and $D$                                                 | fails under the default greedy pool; a hash join's build side doesn't spill                                                                                             | Engine work in `MaterializedCte`, the memory pool and the hash join, outside the rule                                                                                                                                             | outside the rule                          | none                                    |

Items 1 to 3 are done (`ORDER BY` through a small analyzer rule that is active only when the option is on). With them, `exclusive` passes 14,979 of the fuzzer's 15,000 queries, and no query returns wrong rows; the 21 left are LATERAL queries that haven't been looked at yet.

## Proposed order

1. **Subqueries in more positions** (gaps 4 and 5; 1 to 3 are done).
   They need only new places where the rule creates dependent joins.
2. **Correctness** (gaps 11 and 12).
   Volatile expressions are wrong on `main` too, so fixing them would be an improvement, not parity.
3. **Single join** (gap 10), once open question 3 is decided.
4. **Sharing $D$** (gap 13), the cost problem the measurements found.
5. **More operators** (gaps 6 to 9), each after its prerequisite.
6. **Unbounded inputs** (gap 14), when streaming queries come into scope.

## Open decisions

- **A per-row fallback.** Should the rule decline what it can't decorrelate, as now, or should there be a per-row fallback as in [#28313](https://github.com/apache/datafusion/issues/28313)? With declining, those queries keep failing as they do on `main`. A fallback adds a physical operator and a logical handoff of about 1,450 lines in [#28313](https://github.com/apache/datafusion/issues/28313).
- **Replacing the existing rules.** Before gaps 1 to 3 were done, `after_existing` returned rows for only 3 of the 22 "Fails today" cases in `subquery_decorrelation.slt`, against 14 with `exclusive`. In 11 cases an existing rule takes the subquery first and raises an error instead of declining, so the new rule never sees it. To get the new rule's coverage, it has to replace the existing rules, not run behind them.
- **Open questions 3, 7 and 8 in [the design](design.md#open-questions).** Gaps 10, 12 and 13 depend on them.

For now there is no per-row fallback, and `after_existing` stays as a transition mode. How to replace the existing rules (move each subquery kind ahead of them once it is as good, make the existing rules decline instead of raising errors, or drop `after_existing`) is still open.
