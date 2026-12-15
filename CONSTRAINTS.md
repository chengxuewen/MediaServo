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
## Gate list (generated from `scripts/all-gates.sh`; 63 sites)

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
31. `check --workspace`
32. `frame meta layout`
33. `viewer x11 gate`
34. `clippy -D --workspace`
35. `server stub --all-targets`
36. `test --workspace (lib)`
37. `v1 fuzz (frame_v1)`
38. `openapi validate`
39. `ffmpeg isolation`
40. `build-c cdylibs`
41. `ffmpeg isolation (full backstop)`
42. `test-cxx`
43. `abi drift+client`
44. `abi ceiling self-test`
45. `delivery smoke`
46. `diag e2e`
47. `deploy host e2e`
48. `package e2e`
49. `sdk examples (B1)`
50. `sdk tree (S1a)`
51. `sdk legs (S3)`
52. `link compat matrix`
53. `auth multiuser`
54. `multipublish bench`
55. `gui example`
56. `viewer dummy`
57. `viewer ui layout`
58. `framebus tools (G4)`
59. `gstreamer`
60. `mediasoup`
61. `cxx header format`
62. `tracked-file leaks`
63. `leaks self-test`
<!-- END:ci-gates -->
