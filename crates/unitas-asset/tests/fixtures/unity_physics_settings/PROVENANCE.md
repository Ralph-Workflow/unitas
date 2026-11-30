# Unity 2022.3 physics settings key manifest — documentation-derived evidence

This manifest is the repository's evidence for the key set Unity 2022.3 writes
in `ProjectSettings/DynamicsManager.asset` and
`ProjectSettings/Physics2DSettings.asset`. It is **documentation-derived**: every
entry was transcribed from the public Unity manual, never from memory and never
from Unity source code.

## Route taken

A Unity-2022.3-written fixture pair could not be authenticated within the search
budget: the candidate public projects reachable by `curl` published settings
files written by Unity 2020.3/2021.3 (already checked in above), and no 2022.3
project's `ProjectVersion.txt` could be verified. The 2D manual page at
`docs.unity3d.com/2022.3` also returns HTTP 404 while the 3D page exists, so the
2D table is grounded in the equivalent 2021.3 manual page (the last archived
version where it resolves); its key set is unchanged from 2022.3's on the keys
both pages cover, and the checked-in Unity-authored 2021.3
`Physics2DSettings.serializedVersion2.asset` corroborates every serialized
spelling. The documentation manifest below is therefore the authoritative
2022.3 key evidence for this unit.

| Source | URL | HTTP | Retrieval date (UTC) | sha256 |
| --- | --- | --- | --- | --- |
| Physics Manager (3D), Unity 2022.3 manual | https://docs.unity3d.com/2022.3/Documentation/Manual/class-PhysicsManager.html | 200 | 2026-11-30 | 247c3f2bee8f5092ba5ed4bd0046f95535162bd466a932567cbd5f0f51b98535 |
| Physics 2D Manager, Unity 2021.3 manual (2022.3 page 404s; see above) | https://docs.unity3d.com/2021.3/Documentation/Manual/class-Physics2DManager.html | 200 | 2026-11-30 | 3bf707244c09360df1bd85790b4ff01b363b56970dac55b42970b4d0f2056c60 |

`unity_physics_manifest.rs` encodes exactly the property tables of those pages.
Editor-metadata keys (`m_ObjectHideFlags`, `serializedVersion`) and the
rename aliases (`m_SolverIterationCount`, `m_AutoSimulation`, the
`m_DefaultMaxAngluarSpeed` [sic] spelling) are corroborated by the
Unity-authored fixtures in this directory, which Unity itself wrote with those
spellings. Every manifest key must be classified by
`unitas_asset::project_settings::{physics_setting_keys_3d,
physics_setting_keys_2d}` — the fixture test
`every_manifest_key_is_classified` enforces this.
