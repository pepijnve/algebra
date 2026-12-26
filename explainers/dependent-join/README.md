# Decorrelating subqueries with a private dependent join node

An mdBook site with the design and the roadmap of `DecorrelateDependentJoins`,
the DataFusion optimizer rule in
[apache/datafusion#28761](https://github.com/apache/datafusion/pull/28761).

- `src/design.md` describes the rule and its private `DependentJoin` node: what
  the rule does, why, and the open questions.
- `src/roadmap.md` lists what the rule would need to cover what
  [apache/datafusion#28313](https://github.com/apache/datafusion/pull/28313)
  covers.

How the code works is described in the module docs of the rule in the PR, not
here.

Build or preview the site with `mdbook build` or `mdbook serve` in this
directory.
