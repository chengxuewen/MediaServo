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
## Gate list (generated from `scripts/all-gates.sh`; 66 sites)

1. `build mediaservo-gates`
2. `agent single source`
3. `agent toolchain`
4. `mcp registry`
5. `design-library tests`
6. `book structure`
7. `english gate self-test`
8. `english only`
9. `brand neutrality`
10. `no deck in field`
11. `example registry`
12. `prod compose safety`
13. `docs link self-test`
14. `docs links`
15. `docs numbering`
16. `promises self-test`
17. `doc promises`
18. `fmt --check (incremental)`
19. `changelog markers (F11-X)`
20. `wire changelog pairing (G3)`
21. `bindings version parity`
22. `release pins (D303)`
23. `crate literal versions`
24. `crate lanes reconciliation`
25. `python retirement closure`
26. `entry contract (E1-E3+golden)`
27. `shellcheck mediaservo.sh (warning+)`
28. `shellcheck verify-deploy.sh`
29. `shellcheck parent shell (warning+)`
30. `verify-deploy self-test`
31. `bindings fresh self-test`
32. `check --workspace`
33. `frame meta layout`
34. `viewer x11 gate`
35. `clippy -D --workspace`
36. `server stub --all-targets`
37. `test --workspace (lib)`
38. `v1 fuzz (frame_v1)`
39. `openapi validate`
40. `ffmpeg isolation`
41. `build-c cdylibs`
42. `ffmpeg isolation (full backstop)`
43. `test-cxx`
44. `abi drift+client`
45. `abi ceiling self-test`
46. `delivery smoke`
47. `diag e2e`
48. `server diag e2e`
49. `deploy host e2e`
50. `diag delivery e2e`
51. `package e2e`
52. `sdk examples (B1)`
53. `sdk tree (S1a)`
54. `sdk legs (S3)`
55. `link compat matrix`
56. `auth multiuser`
57. `multipublish bench`
58. `gui example`
59. `viewer dummy`
60. `viewer ui layout`
61. `framebus tools (G4)`
62. `gstreamer`
63. `mediasoup`
64. `cxx header format`
65. `tracked-file leaks`
66. `leaks self-test`
<!-- END:ci-gates -->
