using UnityEngine;

namespace Unitas.Bridge
{
    /// <summary>
    /// Shared scene-attachment contract for binding a created script to a scene-bound
    /// <see cref="GameObject"/> with a non-zero native entity ID.
    /// </summary>
    public static class SceneAttachment
    {
        /// <summary>
        /// Ensures <paramref name="script"/> is attached to a non-destroyed <see cref="GameObject"/>
        /// and assigns <paramref name="entityId"/> as its native scene entity ID.
        /// </summary>
        public static GameObject AttachScriptToEntity(
            MonoBehaviour script,
            ulong entityId,
            string fallbackObjectName)
        {
            GameObject? owner = script.gameObject;
            if (owner == null || owner.IsDestroyed)
            {
                string objectName = string.IsNullOrEmpty(script.name)
                    ? fallbackObjectName
                    : script.name;
                using (GameObject.SuppressRuntimeCreation())
                {
                    owner = new GameObject(objectName);
                }

                owner.AttachComponent(script, script.AttachedRuntimeType ?? typeof(MonoBehaviour));
            }

            owner.AssignNativeEntityId(entityId);
            return owner;
        }

        /// <summary>
        /// Returns <see langword="true"/> when <paramref name="gameObject"/> is alive and bound
        /// to a non-zero native scene entity ID.
        /// </summary>
        public static bool HasSceneEntity(GameObject? gameObject)
        {
            return gameObject != null && !gameObject.IsDestroyed && gameObject.NativeEntityId != 0;
        }
    }
}
