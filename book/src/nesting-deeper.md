# Nesting deeper

The 2015 algorithm is bottom-up: unnest the innermost dependent join first, then the next one out.
That always terminates and always removes every dependent join.
But with several levels of nesting, the plans it produces can get expensive.

```sql
-- Students with an exam on which nobody else did better
SELECT s.name FROM students s
WHERE EXISTS (
  SELECT * FROM exams e
  WHERE e.sid = s.id AND
        e.grade <= (SELECT min(e2.grade) FROM exams e2
                    WHERE e2.course = e.course AND NOT (e2.sid = s.id)))
```

The innermost subquery reads `e.course` from the middle level and `s.id` from the outer level.
Here's what the library's `decorrelate` produces:

<div class="code out">
<div class="lab">explain_short(&amp;decorrelate(&amp;q))</div>

```text
Π[s.name]
  ⋉[e.sid = s.id; natural s.id]
    scan s
    σ[(e.grade < m OR e.grade = m)]
      ⋈[true; natural e.course]
        scan e
        Π[e.course, m, s.id]
          χ[m: m']
            ⟕[true; natural e.course, s.id]
              domain#1
                Π_set[e.course, s.id]
                  σ[e.sid = s.id]
                    ⋈[true]
                      domain#2
                        Π_set[s.id]
                          scan s
                      scan e
              Γ[e.course, s.id; m': min(e2.grade)]
                σ[(e2.course = e.course AND NOT e2.sid = s.id)]
                  ⋈[true]
                    domain#1
                      Π_set[e.course, s.id]
                        σ[e.sid = s.id]
                          ⋈[true]
                            domain#2
                              Π_set[s.id]
                                scan s
                            scan e
                    scan e2
```

</div>

The decorrelated plan is correct, and there are no dependent joins left.
But `Π_set[s.id](scan s)` appears twice, on top of the scan of `students` at the top of the plan.
The plan numbers it `domain#2`: it is the outer pass's $D$.
`domain#1` is the inner pass's domain, which appears twice as well.
Each pass builds its domain from the plan as it is at that moment.
The inner pass ran first, while `s.id` was still a free variable, so its domain `Π_set[e.course, s.id]` could only be computed by joining in the outer students.
The outer pass then pushed its own $D$ through the result, which copied the domain computation into every branch that reads `s.id`.

<!-- REVIEW: Unexplained details in the plan above: σ[(e.grade < m OR e.grade = m)] is how cod prints <=, and χ[m: m'] has no coalesce because min(∅) is NULL.
Each needs a sentence.
The snippet also uses a q that no snippet defines. -->

## What the 2025 paper changes

In *Improving Unnesting of Complex Queries* [[Neumann 2025, §2.3](bibliography.md#ref-neumann2025)], Neumann shows that this bottom-up order can degenerate on deeply nested queries, such as SQL generated from user-defined functions.
In his example, after unnesting the lower dependent join, the outer pass ends up evaluating the inner query over the *cross product* of two domains: every combination of values from both, instead of only the combinations that actually occur together.
The result is still correct, because a later join removes the combinations that don't occur, but computing them is wasted work.
If each domain has a few thousand values, the cross product has millions of combinations, while the join of the two tables may have only thousands.
The paper proposes a top-down variant that avoids this.

> The library's `decorrelate` implements the 2015 bottom-up algorithm.
> Its `decorrelate_with` implements the top-down variant as well.
> The top-down variant would be a natural next chapter, and the query above would make a good before-and-after example for it.
