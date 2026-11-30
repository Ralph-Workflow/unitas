# Provenance — real Unity-authored physics settings fixtures

These fixtures are **Unity-written, unmodified**: every byte was downloaded over
HTTPS from a public repository that ships the file inside a real Unity project's
`ProjectSettings/` folder and copied here verbatim (no re-serialisation, no key
added or removed).

Retrieved: **2026-11-29** (local, UTC-08:00) = 2026-11-30 UTC, via `curl -fsSL`.

| Fixture | Source URL | `serializedVersion` | Unity version era |
| --- | --- | --- | --- |
| `DynamicsManager.serializedVersion11.asset` | https://gitlab.tuebingen.mpg.de/jtesch/smplx-unity/-/raw/master/ProjectSettings/DynamicsManager.asset | 11 | Unity 2020.3.8f1 (507919d4fff5) — `ProjectSettings/ProjectVersion.txt` of the same project |
| `DynamicsManager.serializedVersion2.asset` | https://raw.githubusercontent.com/firebase/quickstart-unity/master/auth/testapp/ProjectSettings/DynamicsManager.asset | 2 | Unity 2021.3.43f1 (6f9470916942) — `auth/testapp/ProjectSettings/ProjectVersion.txt` of the same project |
| `Physics2DSettings.serializedVersion2.asset` | https://raw.githubusercontent.com/firebase/quickstart-unity/master/auth/testapp/ProjectSettings/Physics2DSettings.asset | 2 | Unity 2021.3.43f1 (6f9470916942) — `auth/testapp/ProjectSettings/ProjectVersion.txt` of the same project |

SHA-256 of the downloaded bytes (identical to the files in this directory):

```
80ba5565beefddabba07863f19983c62409753fb36bff400fe36cf9a7db94690  DynamicsManager.serializedVersion11.asset
2771f6ca5cec80b470a2848aa9f45038c197fdca7033fd12d7131f48325dd0d6  DynamicsManager.serializedVersion2.asset
386d1818d4cb5db1880e3652168b2bf7e34a4f7639ecc66240d14fc069a9792f  Physics2DSettings.serializedVersion2.asset
```

These are the only physics-settings evidence in the repository that Unity itself
wrote; `samples/marble-rush/ProjectSettings/DynamicsManager.asset` is written by
unitas and is deliberately not used as evidence of Unity's key set.
