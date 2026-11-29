using System;
using System.Collections;
using System.Collections.Generic;

namespace UnityEngine
{
    public class CustomYieldInstruction : IEnumerator
    {
        public virtual bool keepWaiting => false;

        public object? Current => null;

        public bool MoveNext() => keepWaiting;

        public virtual void Reset()
        {
        }
    }

    public sealed class WaitWhile : CustomYieldInstruction
    {
        public WaitWhile(Func<bool> predicate)
        {
            if (predicate == null)
            {
                throw new ArgumentNullException(nameof(predicate));
            }

            Predicate = predicate;
        }

        public Func<bool> Predicate { get; }

        public override bool keepWaiting => Predicate();
    }

    public static class CoroutineScheduler
    {
        private enum WaitKind
        {
            NextFrame,
            Seconds,
            SecondsRealtime,
            FixedUpdate,
            EndOfFrame,
            Until,
            While,
            ChildCoroutine,
            AsyncOperation
        }

        private interface INamedCoroutineFactory
        {
            IEnumerator? TryCreateZeroArg();

            IEnumerator? TryCreateWithArg<T>(T value);
        }

        private sealed class ZeroArgCoroutineFactory : INamedCoroutineFactory
        {
            private readonly Func<IEnumerator> _factory;

            public ZeroArgCoroutineFactory(Func<IEnumerator> factory)
            {
                _factory = factory;
            }

            public IEnumerator? TryCreateZeroArg() => _factory();

            public IEnumerator? TryCreateWithArg<T>(T value)
            {
                _ = value;
                return _factory();
            }
        }

        private sealed class TypedArgCoroutineFactory<TArg> : INamedCoroutineFactory
        {
            private readonly Func<TArg, IEnumerator> _factory;

            public TypedArgCoroutineFactory(Func<TArg, IEnumerator> factory)
            {
                _factory = factory;
            }

            public IEnumerator? TryCreateZeroArg() => _factory(default!);

            public IEnumerator? TryCreateWithArg<T>(T value)
            {
                if (value is TArg typed)
                {
                    return _factory(typed);
                }

                if (value is null && default(TArg) is null)
                {
                    return _factory(default!);
                }

                return null;
            }
        }

        private sealed class CoroutineEntry
        {
            public CoroutineEntry(MonoBehaviour owner, Coroutine handle, IEnumerator routine, string? methodName)
            {
                Owner = owner;
                Handle = handle;
                RootRoutine = routine;
                MethodName = methodName ?? string.Empty;
                Enumerators = new Stack<IEnumerator>();
                Enumerators.Push(routine);
                Wait = WaitKind.NextFrame;
            }

            public MonoBehaviour Owner { get; }

            public Coroutine Handle { get; }

            public IEnumerator RootRoutine { get; }

            public string MethodName { get; }

            public Stack<IEnumerator> Enumerators { get; }

            public WaitKind Wait { get; set; }

            public float RemainingSeconds { get; set; }

            public Func<bool>? Predicate { get; set; }

            public AsyncOperation? AsyncOperation { get; set; }

            public Coroutine? Child { get; set; }
        }

        private static readonly List<CoroutineEntry> Entries = new List<CoroutineEntry>();
        private static readonly Dictionary<int, Dictionary<string, INamedCoroutineFactory>> NamedFactories =
            new Dictionary<int, Dictionary<string, INamedCoroutineFactory>>();

        public static int ActiveCount => Entries.Count;

        public static void RegisterMethod(MonoBehaviour owner, string methodName, Func<IEnumerator> factory)
        {
            if (owner is null)
            {
                throw new ArgumentNullException(nameof(owner));
            }

            if (string.IsNullOrEmpty(methodName))
            {
                throw new ArgumentException("Method name cannot be null or empty.", nameof(methodName));
            }

            if (factory == null)
            {
                throw new ArgumentNullException(nameof(factory));
            }

            int id = owner.GetInstanceID();
            if (!NamedFactories.TryGetValue(id, out Dictionary<string, INamedCoroutineFactory>? map))
            {
                map = new Dictionary<string, INamedCoroutineFactory>(StringComparer.Ordinal);
                NamedFactories[id] = map;
            }

            map[methodName] = new ZeroArgCoroutineFactory(factory);
        }

        public static void RegisterMethod<T>(MonoBehaviour owner, string methodName, Func<T, IEnumerator> factory)
        {
            if (owner is null)
            {
                throw new ArgumentNullException(nameof(owner));
            }

            if (string.IsNullOrEmpty(methodName))
            {
                throw new ArgumentException("Method name cannot be null or empty.", nameof(methodName));
            }

            if (factory == null)
            {
                throw new ArgumentNullException(nameof(factory));
            }

            int id = owner.GetInstanceID();
            if (!NamedFactories.TryGetValue(id, out Dictionary<string, INamedCoroutineFactory>? map))
            {
                map = new Dictionary<string, INamedCoroutineFactory>(StringComparer.Ordinal);
                NamedFactories[id] = map;
            }

            map[methodName] = new TypedArgCoroutineFactory<T>(factory);
        }

        public static Coroutine? StartByName(MonoBehaviour owner, string methodName)
        {
            if (owner is null)
            {
                throw new ArgumentNullException(nameof(owner));
            }

            if (string.IsNullOrEmpty(methodName))
            {
                Debug.LogError("Coroutine name cannot be null or empty.", owner);
                return null;
            }

            if (owner.gameObject != null && !owner.gameObject.activeInHierarchy)
            {
                string objectName = string.IsNullOrEmpty(owner.gameObject.name) ? "GameObject" : owner.gameObject.name;
                Debug.LogError(
                    "Coroutine couldn't be started because the the game object '"
                    + objectName
                    + "' is inactive!",
                    owner);
                return null;
            }

            if (IsDestroyedOwner(owner))
            {
                return null;
            }

            IEnumerator? routine = ResolveNamedEnumerator(owner, methodName);
            if (routine == null)
            {
                Debug.LogError(
                    "Coroutine '"
                    + methodName
                    + "' couldn't be started!",
                    owner);
                return null;
            }

            return Start(owner, routine, methodName);
        }

        public static Coroutine? StartByName<T>(MonoBehaviour owner, string methodName, T value)
        {
            if (owner is null)
            {
                throw new ArgumentNullException(nameof(owner));
            }

            if (string.IsNullOrEmpty(methodName))
            {
                Debug.LogError("Coroutine name cannot be null or empty.", owner);
                return null;
            }

            if (owner.gameObject != null && !owner.gameObject.activeInHierarchy)
            {
                string objectName = string.IsNullOrEmpty(owner.gameObject.name) ? "GameObject" : owner.gameObject.name;
                Debug.LogError(
                    "Coroutine couldn't be started because the the game object '"
                    + objectName
                    + "' is inactive!",
                    owner);
                return null;
            }

            if (IsDestroyedOwner(owner))
            {
                return null;
            }

            IEnumerator? routine = ResolveNamedEnumerator(owner, methodName, value);
            if (routine == null)
            {
                Debug.LogError(
                    "Coroutine '"
                    + methodName
                    + "' couldn't be started!",
                    owner);
                return null;
            }

            return Start(owner, routine, methodName);
        }

        private static IEnumerator? ResolveNamedEnumerator(MonoBehaviour owner, string methodName)
        {
            if (NamedFactories.TryGetValue(owner.GetInstanceID(), out Dictionary<string, INamedCoroutineFactory>? map)
                && map.TryGetValue(methodName, out INamedCoroutineFactory? factory))
            {
                IEnumerator? created = factory.TryCreateZeroArg();
                if (created != null)
                {
                    return created;
                }
            }

            return owner.ResolveNamedCoroutine(methodName);
        }

        private static IEnumerator? ResolveNamedEnumerator<T>(MonoBehaviour owner, string methodName, T value)
        {
            if (NamedFactories.TryGetValue(owner.GetInstanceID(), out Dictionary<string, INamedCoroutineFactory>? map)
                && map.TryGetValue(methodName, out INamedCoroutineFactory? factory))
            {
                IEnumerator? created = factory.TryCreateWithArg(value);
                if (created != null)
                {
                    return created;
                }
            }

            return owner.ResolveNamedCoroutine(methodName, value);
        }

        public static Coroutine Start(MonoBehaviour owner, IEnumerator routine) =>
            Start(owner, routine, null);

        public static Coroutine Start(MonoBehaviour owner, IEnumerator routine, string? methodName)
        {
            if (owner is null)
            {
                throw new ArgumentNullException(nameof(owner));
            }

            if (routine == null)
            {
                throw new ArgumentNullException(nameof(routine));
            }

            Coroutine handle = new Coroutine();
            if (owner.gameObject != null && !owner.gameObject.activeInHierarchy)
            {
                string objectName = string.IsNullOrEmpty(owner.gameObject.name) ? "GameObject" : owner.gameObject.name;
                Debug.LogError(
                    "Coroutine couldn't be started because the the game object '"
                    + objectName
                    + "' is inactive!",
                    owner);
                handle.IsCompleted = true;
                return handle;
            }

            if (IsDestroyedOwner(owner))
            {
                handle.IsCompleted = true;
                return handle;
            }

            CoroutineEntry entry = new CoroutineEntry(owner, handle, routine, methodName);
            Entries.Add(entry);
            AdvanceEntry(entry);
            return handle;
        }

        public static void StopByName(MonoBehaviour owner, string methodName)
        {
            if (owner is null)
            {
                throw new ArgumentNullException(nameof(owner));
            }

            if (string.IsNullOrEmpty(methodName))
            {
                return;
            }

            for (int i = Entries.Count - 1; i >= 0; i--)
            {
                CoroutineEntry entry = Entries[i];
                if (ReferenceEquals(entry.Owner, owner)
                    && !string.IsNullOrEmpty(entry.MethodName)
                    && string.Equals(entry.MethodName, methodName, StringComparison.Ordinal))
                {
                    entry.Handle.IsCompleted = true;
                    Entries.RemoveAt(i);
                }
            }
        }

        public static void Stop(MonoBehaviour owner, IEnumerator routine)
        {
            if (owner is null)
            {
                throw new ArgumentNullException(nameof(owner));
            }

            if (routine == null)
            {
                throw new ArgumentNullException(nameof(routine));
            }

            for (int i = Entries.Count - 1; i >= 0; i--)
            {
                CoroutineEntry entry = Entries[i];
                if (ReferenceEquals(entry.Owner, owner)
                    && (ReferenceEquals(entry.RootRoutine, routine) || entry.Enumerators.Contains(routine)))
                {
                    entry.Handle.IsCompleted = true;
                    Entries.RemoveAt(i);
                }
            }
        }

        public static void Stop(Coroutine coroutine)
        {
            if (coroutine == null)
            {
                throw new ArgumentNullException(nameof(coroutine));
            }

            coroutine.IsCompleted = true;
            for (int i = Entries.Count - 1; i >= 0; i--)
            {
                if (ReferenceEquals(Entries[i].Handle, coroutine))
                {
                    Entries.RemoveAt(i);
                }
            }
        }

        public static void StopAll(MonoBehaviour owner)
        {
            if (owner is null)
            {
                throw new ArgumentNullException(nameof(owner));
            }

            RemoveForOwner(owner);
        }

        public static void StopAll()
        {
            for (int i = 0; i < Entries.Count; i++)
            {
                Entries[i].Handle.IsCompleted = true;
            }

            Entries.Clear();
        }

        public static void OwnerDeactivated(MonoBehaviour owner)
        {
            if (owner is null)
            {
                throw new ArgumentNullException(nameof(owner));
            }

            RemoveForOwner(owner);
        }

        public static void OwnerDestroyed(MonoBehaviour owner)
        {
            if (owner is null)
            {
                throw new ArgumentNullException(nameof(owner));
            }

            NamedFactories.Remove(owner.GetInstanceID());
            RemoveForOwner(owner);
        }

        public static void PumpFixed()
        {
            List<CoroutineEntry> snapshot = new List<CoroutineEntry>(Entries);
            for (int i = 0; i < snapshot.Count; i++)
            {
                CoroutineEntry entry = snapshot[i];
                if (entry.Handle.IsCompleted || !IsOwnerActive(entry.Owner))
                {
                    continue;
                }

                if (entry.Wait == WaitKind.FixedUpdate)
                {
                    AdvanceEntry(entry);
                }
            }

            ResumeCompletedChildWaiters();
        }

        public static void PumpFrame()
        {
            List<CoroutineEntry> snapshot = new List<CoroutineEntry>(Entries);
            List<CoroutineEntry> endOfFrameEntries = new List<CoroutineEntry>();

            for (int i = 0; i < snapshot.Count; i++)
            {
                CoroutineEntry entry = snapshot[i];
                if (entry.Handle.IsCompleted || !IsOwnerActive(entry.Owner))
                {
                    continue;
                }

                switch (entry.Wait)
                {
                    case WaitKind.NextFrame:
                        AdvanceEntry(entry);
                        break;

                    case WaitKind.Seconds:
                        entry.RemainingSeconds -= Time.deltaTime;
                        if (entry.RemainingSeconds <= 1e-6f)
                        {
                            AdvanceEntry(entry);
                        }
                        break;

                    case WaitKind.SecondsRealtime:
                        entry.RemainingSeconds -= Time.unscaledDeltaTime;
                        if (entry.RemainingSeconds <= 1e-6f)
                        {
                            AdvanceEntry(entry);
                        }
                        break;

                    case WaitKind.Until:
                        if (EvaluatePredicate(entry, true))
                        {
                            AdvanceEntry(entry);
                        }
                        break;

                    case WaitKind.While:
                        if (EvaluatePredicate(entry, false))
                        {
                            AdvanceEntry(entry);
                        }
                        break;

                    case WaitKind.ChildCoroutine:
                        if (entry.Child == null || entry.Child.IsCompleted)
                        {
                            AdvanceEntry(entry);
                        }
                        break;

                    case WaitKind.AsyncOperation:
                        if (entry.AsyncOperation == null || entry.AsyncOperation.isDone)
                        {
                            AdvanceEntry(entry);
                        }
                        break;

                    case WaitKind.EndOfFrame:
                        endOfFrameEntries.Add(entry);
                        break;

                    case WaitKind.FixedUpdate:
                        break;
                }
            }

            ResumeCompletedChildWaiters();

            for (int i = 0; i < endOfFrameEntries.Count; i++)
            {
                CoroutineEntry entry = endOfFrameEntries[i];
                if (entry.Handle.IsCompleted || !IsOwnerActive(entry.Owner))
                {
                    continue;
                }

                if (entry.Wait == WaitKind.EndOfFrame)
                {
                    AdvanceEntry(entry);
                }
            }

            ResumeCompletedChildWaiters();
        }

        private static void ResumeCompletedChildWaiters()
        {
            bool progressed = true;
            while (progressed)
            {
                progressed = false;
                List<CoroutineEntry> snapshot = new List<CoroutineEntry>(Entries);
                for (int i = 0; i < snapshot.Count; i++)
                {
                    CoroutineEntry entry = snapshot[i];
                    if (entry.Handle.IsCompleted || !IsOwnerActive(entry.Owner))
                    {
                        continue;
                    }

                    if (entry.Wait == WaitKind.ChildCoroutine && (entry.Child == null || entry.Child.IsCompleted))
                    {
                        AdvanceEntry(entry);
                        progressed = true;
                    }
                }
            }
        }

        private static bool IsDestroyedOwner(MonoBehaviour owner)
        {
            return owner is not null && owner == null;
        }

        private static bool IsOwnerActive(MonoBehaviour owner)
        {
            return owner.gameObject == null || owner.gameObject.activeInHierarchy;
        }

        private static void RemoveForOwner(MonoBehaviour owner)
        {
            for (int i = Entries.Count - 1; i >= 0; i--)
            {
                if (ReferenceEquals(Entries[i].Owner, owner))
                {
                    Entries[i].Handle.IsCompleted = true;
                    Entries.RemoveAt(i);
                }
            }
        }

        private static void CompleteEntry(CoroutineEntry entry)
        {
            entry.Handle.IsCompleted = true;
            Entries.Remove(entry);
        }

        private static bool EvaluatePredicate(CoroutineEntry entry, bool resumeWhenTrue)
        {
            Func<bool>? predicate = entry.Predicate;
            if (predicate == null)
            {
                return true;
            }

            Object? previousOrigin = LogRecorder.CurrentOrigin;
            LogRecorder.CurrentOrigin = entry.Owner;
            try
            {
                bool result = predicate();
                return resumeWhenTrue ? result : !result;
            }
            catch (Exception ex) when (!(ex is OutOfMemoryException))
            {
                Debug.LogException(ex, entry.Owner);
                CompleteEntry(entry);
                return false;
            }
            finally
            {
                LogRecorder.CurrentOrigin = previousOrigin;
            }
        }

        private static void AdvanceEntry(CoroutineEntry entry)
        {
            Object? previousOrigin = LogRecorder.CurrentOrigin;
            LogRecorder.CurrentOrigin = entry.Owner;
            try
            {
                while (!entry.Handle.IsCompleted && entry.Enumerators.Count > 0)
                {
                    if (!IsOwnerActive(entry.Owner))
                    {
                        CompleteEntry(entry);
                        return;
                    }

                    IEnumerator currentEnumerator = entry.Enumerators.Peek();
                    bool movedNext;
                    try
                    {
                        movedNext = currentEnumerator.MoveNext();
                    }
                    catch (Exception ex) when (!(ex is OutOfMemoryException))
                    {
                        Debug.LogException(ex, entry.Owner);
                        CompleteEntry(entry);
                        return;
                    }

                    if (entry.Handle.IsCompleted)
                    {
                        return;
                    }

                    if (!movedNext)
                    {
                        entry.Enumerators.Pop();
                        continue;
                    }

                    object? yielded = currentEnumerator.Current;
                    if (yielded == null)
                    {
                        entry.Wait = WaitKind.NextFrame;
                        entry.Child = null;
                        entry.Predicate = null;
                        return;
                    }

                    if (yielded is WaitForSeconds waitSeconds)
                    {
                        entry.Wait = WaitKind.Seconds;
                        entry.RemainingSeconds = waitSeconds.Seconds;
                        entry.Child = null;
                        entry.Predicate = null;
                        return;
                    }

                    if (yielded is WaitForSecondsRealtime waitRealtime)
                    {
                        entry.Wait = WaitKind.SecondsRealtime;
                        entry.RemainingSeconds = waitRealtime.Seconds;
                        entry.Child = null;
                        entry.Predicate = null;
                        return;
                    }

                    if (yielded is WaitForFixedUpdate)
                    {
                        entry.Wait = WaitKind.FixedUpdate;
                        entry.Child = null;
                        entry.Predicate = null;
                        return;
                    }

                    if (yielded is WaitForEndOfFrame)
                    {
                        entry.Wait = WaitKind.EndOfFrame;
                        entry.Child = null;
                        entry.Predicate = null;
                        return;
                    }

                    if (yielded is WaitUntil waitUntil)
                    {
                        entry.Wait = WaitKind.Until;
                        entry.Predicate = waitUntil.Predicate;
                        entry.Child = null;
                        return;
                    }

                    if (yielded is WaitWhile waitWhile)
                    {
                        entry.Wait = WaitKind.While;
                        entry.Predicate = waitWhile.Predicate;
                        entry.Child = null;
                        return;
                    }

                    if (yielded is AsyncOperation yieldedAsyncOperation)
                    {
                        entry.Wait = WaitKind.AsyncOperation;
                        entry.AsyncOperation = yieldedAsyncOperation;
                        entry.Child = null;
                        entry.Predicate = null;
                        return;
                    }

                    if (yielded is CustomYieldInstruction customYield)
                    {
                        entry.Wait = WaitKind.While;
                        entry.Predicate = () => customYield.keepWaiting;
                        entry.Child = null;
                        return;
                    }

                    if (yielded is Coroutine childCoroutine)
                    {
                        if (childCoroutine.IsCompleted)
                        {
                            continue;
                        }

                        entry.Wait = WaitKind.ChildCoroutine;
                        entry.Child = childCoroutine;
                        entry.Predicate = null;
                        return;
                    }

                    if (yielded is IEnumerator nestedEnumerator)
                    {
                        entry.Enumerators.Push(nestedEnumerator);
                        continue;
                    }

                    entry.Wait = WaitKind.NextFrame;
                    entry.Child = null;
                    entry.Predicate = null;
                    return;
                }

                CompleteEntry(entry);
            }
            finally
            {
                LogRecorder.CurrentOrigin = previousOrigin;
            }
        }
    }
}
