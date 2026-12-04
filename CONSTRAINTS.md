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
## Gate list (generated from `scripts/all-gates.sh`; 57 sites)

1. `build mediaservo-gates`
2. `agent single source`
3. `agent toolchain`
4. `mcp registry`
5. `design-library tests`
6. `book structure`
7. `english gate self-test`
8. `english only`
9. `brand neutrality`
10. `prod compose safety`
11. `docs link self-test`
12. `docs links`
13. `docs numbering`
14. `promises self-test`
15. `doc promises`
16. `fmt --check (incremental)`
17. `changelog markers (F11-X)`
18. `wire changelog pairing (G3)`
19. `bindings version parity`
20. `release pins (D303)`
21. `crate literal versions`
22. `crate lanes reconciliation`
23. `python retirement closure`
24. `entry contract (E1-E3+golden)`
25. `shellcheck mediaservo.sh (warning+)`
26. `shellcheck verify-deploy.sh`
27. `shellcheck parent shell (warning+)`
28. `verify-deploy self-test`
29. `check --workspace`
30. `frame meta layout`
31. `viewer x11 gate`
32. `clippy -D --workspace`
33. `server stub --all-targets`
34. `test --workspace (lib)`
35. `v1 fuzz (frame_v1)`
36. `openapi validate`
37. `build-c cdylibs`
38. `test-cxx`
39. `abi drift+client`
40. `delivery smoke`
41. `deploy host e2e`
42. `package e2e`
43. `sdk examples (B1)`
44. `sdk tree (S1a)`
45. `sdk legs (S3)`
46. `link compat matrix`
47. `auth multiuser`
48. `multipublish bench`
49. `gui example`
50. `viewer dummy`
51. `viewer ui layout`
52. `framebus tools (G4)`
53. `gstreamer`
54. `mediasoup`
55. `cxx header format`
56. `tracked-file leaks`
57. `leaks self-test`
<!-- END:ci-gates -->
