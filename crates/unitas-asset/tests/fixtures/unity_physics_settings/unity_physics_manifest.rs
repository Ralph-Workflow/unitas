//! Unity 2022.3 physics settings key manifest, transcribed from the public
//! Unity manual pages recorded in `PROVENANCE.md` (never from memory, never
//! from Unity source code). The fixture tests assert that every key listed here
//! is classified by the physics setting registry.
//!
//! Every entry is either a property documented on the manual page (the first
//! block), the editor metadata the Unity-authored fixtures show Unity writes,
//! or a rename alias corroborated by a Unity-authored fixture.

/// The serialized keys of `ProjectSettings/DynamicsManager.asset`: the
/// properties on the Unity 2022.3 Physics Manager manual page, the editor
/// metadata, and the rename aliases a Unity-authored fixture carries
/// (`m_SolverIterationCount`, the `m_DefaultMaxAngluarSpeed` [sic] spelling).
pub const PHYSICS_MANAGER_2022_3_KEYS: &[&str] = &[
    // Editor metadata (Unity-authored fixtures carry both keys).
    "m_ObjectHideFlags",
    "serializedVersion",
    // Documented properties, in the manual page's order.
    "m_Gravity",                         // Gravity
    "m_DefaultMaterial",                 // Default Material
    "m_BounceThreshold",                 // Bounce Threshold
    "m_DefaultMaxDepenetrationVelocity", // Default Max Depenetration Velocity
    "m_SleepThreshold",                  // Sleep Threshold
    "m_DefaultContactOffset",            // Default Contact Offset
    "m_DefaultSolverIterations",         // Default Solver Iterations
    "m_DefaultSolverVelocityIterations", // Default Solver Velocity Iterations
    "m_QueriesHitBackfaces",             // Queries Hit Backfaces
    "m_QueriesHitTriggers",              // Queries Hit Triggers
    "m_EnableAdaptiveForce",             // Enable Adaptive Force
    "m_ContactsGeneration",              // Contacts Generation
    "m_SimulationMode",                  // Simulation Mode
    "m_AutoSyncTransforms",              // Auto Sync Transforms
    "m_ReuseCollisionCallbacks",         // Reuse Collision Callbacks
    "m_InvokeCollisionCallbacks",        // Invoke Collision Callbacks
    "m_ClothGravity",                    // Cloth Gravity
    "m_ContactPairsMode",                // Contact Pairs Mode
    "m_BroadphaseType",                  // Broadphase Type
    "m_WorldBounds",                     // World Bounds
    "m_WorldSubdivisions",               // World Subdivisions
    "m_FrictionType",                    // Friction Type
    "m_EnableEnhancedDeterminism",       // Enable Enhanced Determinism
    "m_EnableUnifiedHeightmaps",         // Enable Unified Heightmaps
    "m_ImprovedPatchFriction",           // Improved Patch Friction
    "m_SolverType",                      // Solver Type
    "m_DefaultMaxAngluarSpeed", // Default Max Angular Speed (Unity-authored fixture spelling)
    "m_FastMotionThreshold",    // Fast Motion Threshold
    "m_LayerCollisionMatrix",   // Layer Collision Matrix
    "m_ClothInterCollisionDistance", // Cloth Inter-Collision Distance
    "m_ClothInterCollisionStiffness", // Cloth Inter-Collision Stiffness
    // Rename aliases a Unity-authored fixture carries beside current names.
    "m_SolverIterationCount", // legacy spelling of m_DefaultSolverIterations
    "m_AutoSimulation",       // legacy switch beside Simulation Mode
];

/// The serialized keys of `ProjectSettings/Physics2DSettings.asset`: the
/// properties on the Unity manual's Physics 2D Manager page (2021.3 archive —
/// the 2022.3 page returns HTTP 404; see `PROVENANCE.md`), the editor metadata,
/// and fixture-corroborated aliases.
pub const PHYSICS_2D_MANAGER_2022_3_KEYS: &[&str] = &[
    // Editor metadata (Unity-authored fixture carries both keys).
    "m_ObjectHideFlags",
    "serializedVersion",
    // Documented properties, in the manual page's order.
    "m_Gravity",                    // Gravity
    "m_DefaultMaterial",            // Default Material
    "m_VelocityIterations",         // Velocity Iterations
    "m_PositionIterations",         // Position Iterations
    "m_VelocityThreshold",          // Velocity Threshold
    "m_MaxLinearCorrection",        // Max Linear Correction
    "m_MaxAngularCorrection",       // Max Angular Correction
    "m_MaxTranslationSpeed",        // Max Translation Speed
    "m_MaxRotationSpeed",           // Max Rotation Speed
    "m_BaumgarteScale",             // Baumgarte Scale
    "m_BaumgarteTimeOfImpactScale", // Baumgarte Time of Impact Scale
    "m_TimeToSleep",                // Time to Sleep
    "m_LinearSleepTolerance",       // Linear Sleep Tolerance
    "m_AngularSleepTolerance",      // Angular Sleep Tolerance
    "m_DefaultContactOffset",       // Default Contact Offset
    "m_SimulationMode",             // Simulation Mode
    "m_QueriesHitTriggers",         // Queries Hit Triggers
    "m_QueriesStartInColliders",    // Queries Start In Colliders
    "m_CallbacksOnDisable",         // Callbacks On Disable
    "m_ReuseCollisionCallbacks",    // Reuse Collision Callbacks
    "m_AutoSyncTransforms",         // Auto Sync Transforms
    "m_LayerCollisionMatrix",       // Layer Collision Matrix
];
