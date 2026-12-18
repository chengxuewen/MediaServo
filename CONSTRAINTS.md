# CONSTRAINTS -- what "done" means here

Two parts: hand-written anti-gaming rules above, generated gate list below.

## Anti-gaming rules
- Never commit with `--no-verify`.
- Never silence a warning with `#[allow]` without a named invariant.
- Never delete or weaken an assertion to make a red gate green.
- Fix the cause, not the gate.
- Never hand-edit a generated layer.
- A silent failure (empty catch, swallowed error, bare return) must carry the reason inline.
- Tests must not shrink silently: removing/skipping/moving an assertion requires the reason
  and the replacement coverage in the commit message.
- Every new or changed gate must demo "deliberate violation -> red, restore -> green" with
  the commands and results in the commit message; no negative demo = not done.
- A new or changed `gate "X"` must ship a paired `gate "X self-test"` (template: the three
  existing pairs in `scripts/all-gates.sh`); this checks the diff increment only -- existing
  gates are not retrofitted.

<!-- BEGIN:ci-gates -->
## Gate list (generated from `scripts/all-gates.sh`; 77 sites)

1. `build mediaservo-gates`
2. `agent single source`
3. `agent toolchain`
4. `mcp registry`
5. `mcp mcap selftest`
6. `design-library tests`
7. `book structure`
8. `english gate self-test`
9. `english only`
10. `brand neutrality`
11. `no deck in field`
12. `example registry`
13. `prod compose safety`
14. `docs link self-test`
15. `docs links`
16. `docs numbering`
17. `promises self-test`
18. `doc promises`
19. `fmt --check (incremental)`
20. `changelog markers (F11-X)`
21. `wire changelog pairing (G3)`
22. `bindings version parity`
23. `release pins (D303)`
24. `crate literal versions`
25. `crate lanes reconciliation`
26. `python retirement closure`
27. `entry contract (E1-E3+golden)`
28. `shellcheck mediaservo.sh (warning+)`
29. `shellcheck verify-deploy.sh`
30. `shellcheck parent shell (warning+)`
31. `verify-deploy self-test`
32. `bindings fresh self-test`
33. `check --workspace`
34. `frame meta layout`
35. `viewer x11 gate`
36. `clippy -D --workspace`
37. `server stub --all-targets`
38. `test --workspace (lib)`
39. `daemon logging selftest`
40. `host logging contract`
41. `foxglove config`
42. `host logging deterministic`
43. `host logging bin units`
44. `server diag bin units`
45. `v1 fuzz (frame_v1)`
46. `openapi validate`
47. `ffmpeg isolation`
48. `build-c cdylibs`
49. `ffmpeg isolation (full backstop)`
50. `test-cxx`
51. `abi drift+client`
52. `abi ceiling self-test`
53. `delivery smoke`
54. `diag e2e`
55. `server diag e2e`
56. `host e2e (full)`
57. `foxglove bridge security`
58. `e2e foxglove bridge`
59. `deploy host e2e`
60. `diag delivery e2e`
61. `mcp mcap perf`
62. `package e2e`
63. `sdk examples (B1)`
64. `sdk tree (S1a)`
65. `sdk legs (S3)`
66. `link compat matrix`
67. `auth multiuser`
68. `multipublish bench`
69. `gui example`
70. `viewer dummy`
71. `viewer ui layout`
72. `framebus tools (G4)`
73. `gstreamer`
74. `mediasoup`
75. `cxx header format`
76. `tracked-file leaks`
77. `leaks self-test`
<!-- END:ci-gates -->
