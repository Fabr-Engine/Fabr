using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

namespace Fabr
{
    public class Vector3
    {
        public float x, y, z;

        public Vector3() { }

        public Vector3(float x, float y, float z)
        {
            this.x = x;
            this.y = y;
            this.z = z;
        }

        public static Vector3 zero => new Vector3(0f, 0f, 0f);
        public static Vector3 one => new Vector3(1f, 1f, 1f);
    }

    public static class Time
    {
        public static float deltaTime;
        public static float time;
    }

    public static class Debug
    {
        public static void Log(object message) => Native.Log(message?.ToString() ?? "");
        public static void LogWarning(object message) => Log(message);
        public static void LogError(object message) => Log(message);
    }

    public enum PrimitiveType
    {
        Sphere,
        Cube,
        Plane,
    }

    public class GameObject
    {
        internal ulong handle;

        internal GameObject(ulong handle)
        {
            this.handle = handle;
        }

        public string name
        {
            get => Native.GetName(handle);
            set => Native.SetName(handle, value);
        }

        public Transform transform => new Transform(handle);

        public bool activeSelf => Native.Bool1(23, handle);

        public bool activeInHierarchy => Native.Bool1(24, handle);

        public void SetActive(bool value) => Native.VoidBool(22, handle, value);

        public static GameObject Find(string name)
        {
            return Native.Find(name, out ulong h) ? new GameObject(h) : null;
        }

        public static GameObject CreatePrimitive(PrimitiveType type)
        {
            long h = Native.HandleStr(21, type.ToString(), 0, false);
            return h < 0 ? null : new GameObject((ulong)h);
        }

        public bool AddComponent(string kind) => Native.Bool2Str(40, handle, kind);

        public bool RemoveComponent(string kind) => Native.Bool2Str(41, handle, kind);

        public bool HasComponent(string kind) => Native.Bool2Str(42, handle, kind);

        public T AddComponent<T>() where T : Component
        {
            string kind = typeof(T).Name;
            if (!AddComponent(kind))
            {
                return null;
            }
            return Component.Create<T>(handle);
        }

        public T GetComponent<T>() where T : Component
        {
            string kind = typeof(T).Name;
            if (!HasComponent(kind))
            {
                return null;
            }
            if (typeof(T) == typeof(AudioSource))
            {
                return (T)(object)new AudioSource(handle);
            }
            if (typeof(T) == typeof(Rigidbody))
            {
                return (T)(object)new Rigidbody(handle);
            }
            if (typeof(T) == typeof(BoxCollider))
            {
                return (T)(object)new BoxCollider(handle);
            }
            if (typeof(T) == typeof(SphereCollider))
            {
                return (T)(object)new SphereCollider(handle);
            }
            return null;
        }
    }

    public class Component
    {
        internal ulong handle;

        internal Component(ulong handle)
        {
            this.handle = handle;
        }

        public GameObject gameObject => new GameObject(handle);

        public Transform transform => new Transform(handle);

        public string name
        {
            get => Native.GetName(handle);
            set => Native.SetName(handle, value);
        }

        internal static T Create<T>(ulong handle) where T : Component
        {
            if (typeof(T) == typeof(AudioSource))
            {
                return (T)(object)new AudioSource(handle);
            }
            if (typeof(T) == typeof(Rigidbody))
            {
                return (T)(object)new Rigidbody(handle);
            }
            if (typeof(T) == typeof(BoxCollider))
            {
                return (T)(object)new BoxCollider(handle);
            }
            if (typeof(T) == typeof(SphereCollider))
            {
                return (T)(object)new SphereCollider(handle);
            }
            return null;
        }
    }

    public class AudioSource : Component
    {
        internal AudioSource(ulong handle) : base(handle) { }

        public void Play() => Native.Audio(17, handle);

        public void Stop() => Native.Audio(18, handle);
    }

    public class Rigidbody : Component
    {
        internal Rigidbody(ulong handle) : base(handle) { }
    }

    public class BoxCollider : Component
    {
        internal BoxCollider(ulong handle) : base(handle) { }
    }

    public class SphereCollider : Component
    {
        internal SphereCollider(ulong handle) : base(handle) { }
    }

    public class Transform
    {
        internal ulong handle;

        internal Transform(ulong handle)
        {
            this.handle = handle;
        }

        public string name
        {
            get => Native.GetName(handle);
            set => Native.SetName(handle, value);
        }

        public Vector3 position
        {
            get => Native.GetVec(5, handle);
            set => Native.SetVec(6, handle, value);
        }

        public Vector3 localPosition
        {
            get => Native.GetVec(31, handle);
            set => Native.SetVec(32, handle, value);
        }

        public Vector3 rotation
        {
            get => Native.GetVec(7, handle);
            set => Native.SetVec(8, handle, value);
        }

        public Vector3 eulerAngles
        {
            get => Native.GetVec(7, handle);
            set => Native.SetVec(8, handle, value);
        }

        public Vector3 localRotation
        {
            get => Native.GetVec(33, handle);
            set => Native.SetVec(34, handle, value);
        }

        public Vector3 localEulerAngles
        {
            get => Native.GetVec(33, handle);
            set => Native.SetVec(34, handle, value);
        }

        public Vector3 localScale
        {
            get => Native.GetVec(9, handle);
            set => Native.SetVec(10, handle, value);
        }

        public Vector3 forward => Native.GetVec(35, handle);

        public Vector3 right => Native.GetVec(36, handle);

        public Vector3 up => Native.GetVec(37, handle);

        public Transform parent
        {
            get
            {
                long p = Native.Handle1(26, handle);
                return p < 0 ? null : new Transform((ulong)p);
            }
            set => Native.Parent(25, handle, value, true);
        }

        public Transform root
        {
            get
            {
                long r = Native.Handle1(30, handle);
                return r < 0 ? null : new Transform((ulong)r);
            }
        }

        public int childCount => (int)Native.Number1(27, handle);

        public Transform GetChild(int index)
        {
            long c = Native.HandleNum(28, handle, index);
            return c < 0 ? null : new Transform((ulong)c);
        }

        public Transform Find(string name)
        {
            long h = Native.HandleStr(29, name, handle, true);
            return h < 0 ? null : new Transform((ulong)h);
        }

        public void SetParent(Transform parent) => SetParent(parent, true);

        public void SetParent(Transform parent, bool worldPositionStays) =>
            Native.Parent(25, handle, parent, worldPositionStays);

        public Vector3 TransformPoint(Vector3 p) => Native.VecPoint(38, handle, p);

        public Vector3 InverseTransformPoint(Vector3 p) => Native.VecPoint(39, handle, p);

        public void Translate(float x, float y, float z) => Native.SetVec(11, handle, new Vector3(x, y, z));

        public void Translate(Vector3 v) => Native.SetVec(11, handle, v);

        public void Rotate(float x, float y, float z) => Native.SetVec(12, handle, new Vector3(x, y, z));

        public void Rotate(Vector3 v) => Native.SetVec(12, handle, v);
    }

    public abstract class FabrBehaviour
    {
        internal GameObject __go;

        public GameObject gameObject => __go;

        public Transform transform => __go.transform;

        public virtual void Awake() { }

        public virtual void Start() { }

        public virtual void FixedUpdate() { }

        public virtual void Update() { }

        public virtual void OnTriggerEnter(GameObject other) { }

        public virtual void OnTriggerExit(GameObject other) { }

        public virtual void OnDestroy() { }
    }

    public static class Object
    {
        public static GameObject Instantiate(GameObject original)
        {
            if (original == null)
            {
                return null;
            }
            if (!Native.Instantiate(original.handle, out ulong h))
            {
                return null;
            }
            return new GameObject(h);
        }

        public static GameObject Instantiate(GameObject original, Vector3 position, Vector3 rotation)
        {
            GameObject clone = Instantiate(original);
            if (clone != null)
            {
                clone.transform.position = position;
                clone.transform.rotation = rotation;
            }
            return clone;
        }

        public static void Destroy(GameObject obj)
        {
            if (obj != null)
            {
                Native.Destroy(obj.handle);
            }
        }
    }

    public static class Physics
    {
        public static bool Raycast(Vector3 origin, Vector3 direction, out GameObject other, float maxDistance = 1000f)
        {
            if (Native.Raycast(origin, direction, maxDistance, out ulong h))
            {
                other = new GameObject(h);
                return true;
            }
            other = null;
            return false;
        }

        public static bool Raycast(Vector3 origin, Vector3 direction, float maxDistance = 1000f)
        {
            return Raycast(origin, direction, out _, maxDistance);
        }
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct FabrVal
    {
        public uint kind;
        public double num;
        public double x;
        public double y;
        public double z;
        public IntPtr ptr;
        public uint len;
    }

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    internal delegate int FabrCallFn(IntPtr userdata, uint op, IntPtr args, uint argc, IntPtr outVal);

    internal static class Native
    {
        internal static FabrCallFn Call;
        internal static IntPtr Userdata;

        private static FabrVal Invoke(uint op, FabrVal[] args)
        {
            int size = Marshal.SizeOf<FabrVal>();
            IntPtr outPtr = Marshal.AllocHGlobal(size);
            IntPtr arr = IntPtr.Zero;
            try
            {
                if (args != null && args.Length > 0)
                {
                    arr = Marshal.AllocHGlobal(size * args.Length);
                    for (int i = 0; i < args.Length; i++)
                    {
                        Marshal.StructureToPtr(args[i], arr + i * size, false);
                    }
                }
                Call(Userdata, op, arr, (uint)(args?.Length ?? 0), outPtr);
                return Marshal.PtrToStructure<FabrVal>(outPtr);
            }
            finally
            {
                if (arr != IntPtr.Zero)
                {
                    Marshal.FreeHGlobal(arr);
                }
                Marshal.FreeHGlobal(outPtr);
            }
        }

        private static FabrVal StringVal(IntPtr ptr, int len)
        {
            return new FabrVal { kind = 5, ptr = ptr, len = (uint)len };
        }

        internal static void Log(string message)
        {
            byte[] bytes = Encoding.UTF8.GetBytes(message);
            IntPtr p = Marshal.AllocHGlobal(Math.Max(bytes.Length, 1));
            try
            {
                Marshal.Copy(bytes, 0, p, bytes.Length);
                Invoke(1, new[] { StringVal(p, bytes.Length) });
            }
            finally
            {
                Marshal.FreeHGlobal(p);
            }
        }

        internal static bool Find(string name, out ulong handle)
        {
            byte[] bytes = Encoding.UTF8.GetBytes(name ?? "");
            IntPtr p = Marshal.AllocHGlobal(Math.Max(bytes.Length, 1));
            try
            {
                Marshal.Copy(bytes, 0, p, bytes.Length);
                FabrVal r = Invoke(2, new[] { StringVal(p, bytes.Length) });
                handle = r.kind == 4 ? (ulong)r.num : 0UL;
                return r.kind == 4;
            }
            finally
            {
                Marshal.FreeHGlobal(p);
            }
        }

        internal static string GetName(ulong h)
        {
            FabrVal r = Invoke(3, new[] { new FabrVal { kind = 4, num = h } });
            if (r.kind != 5 || r.ptr == IntPtr.Zero || r.len == 0)
            {
                return "";
            }
            byte[] buf = new byte[r.len];
            Marshal.Copy(r.ptr, buf, 0, (int)r.len);
            return Encoding.UTF8.GetString(buf);
        }

        internal static void SetName(ulong h, string name)
        {
            byte[] bytes = Encoding.UTF8.GetBytes(name ?? "");
            IntPtr p = Marshal.AllocHGlobal(Math.Max(bytes.Length, 1));
            try
            {
                Marshal.Copy(bytes, 0, p, bytes.Length);
                Invoke(4, new[] { new FabrVal { kind = 4, num = h }, StringVal(p, bytes.Length) });
            }
            finally
            {
                Marshal.FreeHGlobal(p);
            }
        }

        internal static Vector3 GetVec(uint op, ulong h)
        {
            FabrVal r = Invoke(op, new[] { new FabrVal { kind = 4, num = h } });
            return r.kind == 3 ? new Vector3((float)r.x, (float)r.y, (float)r.z) : new Vector3();
        }

        internal static void SetVec(uint op, ulong h, Vector3 v)
        {
            if (v == null)
            {
                v = new Vector3();
            }
            Invoke(op, new[] { new FabrVal { kind = 4, num = h }, new FabrVal { kind = 3, x = v.x, y = v.y, z = v.z } });
        }

        internal static void Destroy(ulong h)
        {
            Invoke(13, new[] { new FabrVal { kind = 4, num = h } });
        }

        internal static bool Raycast(Vector3 origin, Vector3 direction, float maxDistance, out ulong handle)
        {
            if (origin == null)
            {
                origin = new Vector3();
            }
            if (direction == null)
            {
                direction = new Vector3();
            }
            FabrVal r = Invoke(16, new[]
            {
                new FabrVal { kind = 3, x = origin.x, y = origin.y, z = origin.z },
                new FabrVal { kind = 3, x = direction.x, y = direction.y, z = direction.z },
                new FabrVal { kind = 2, num = maxDistance },
            });
            handle = r.kind == 4 ? (ulong)r.num : 0UL;
            return r.kind == 4;
        }

        internal static bool Instantiate(ulong h, out ulong handle)
        {
            FabrVal r = Invoke(19, new[] { new FabrVal { kind = 4, num = h } });
            handle = r.kind == 4 ? (ulong)r.num : 0UL;
            return r.kind == 4;
        }

        internal static void Audio(uint op, ulong h)
        {
            Invoke(op, new[] { new FabrVal { kind = 4, num = h } });
        }

        private static FabrVal Str(ref IntPtr alloc, string s)
        {
            byte[] bytes = Encoding.UTF8.GetBytes(s ?? "");
            alloc = Marshal.AllocHGlobal(Math.Max(bytes.Length, 1));
            Marshal.Copy(bytes, 0, alloc, bytes.Length);
            return StringVal(alloc, bytes.Length);
        }

        internal static bool Bool1(uint op, ulong h)
        {
            FabrVal r = Invoke(op, new[] { new FabrVal { kind = 4, num = h } });
            return r.kind == 1 && r.num != 0.0;
        }

        internal static void VoidBool(uint op, ulong h, bool v)
        {
            Invoke(op, new[] { new FabrVal { kind = 4, num = h }, new FabrVal { kind = 1, num = v ? 1.0 : 0.0 } });
        }

        internal static bool Bool2Str(uint op, ulong h, string s)
        {
            IntPtr alloc = IntPtr.Zero;
            try
            {
                FabrVal sv = Str(ref alloc, s);
                FabrVal r = Invoke(op, new[] { new FabrVal { kind = 4, num = h }, sv });
                return r.kind == 1 && r.num != 0.0;
            }
            finally
            {
                if (alloc != IntPtr.Zero)
                {
                    Marshal.FreeHGlobal(alloc);
                }
            }
        }

        internal static long Handle1(uint op, ulong h)
        {
            FabrVal r = Invoke(op, new[] { new FabrVal { kind = 4, num = h } });
            return r.kind == 4 ? (long)(ulong)r.num : -1L;
        }

        internal static double Number1(uint op, ulong h)
        {
            FabrVal r = Invoke(op, new[] { new FabrVal { kind = 4, num = h } });
            return r.kind == 2 ? r.num : 0.0;
        }

        internal static long HandleNum(uint op, ulong h, int n)
        {
            FabrVal r = Invoke(op, new[] { new FabrVal { kind = 4, num = h }, new FabrVal { kind = 2, num = n } });
            return r.kind == 4 ? (long)(ulong)r.num : -1L;
        }

        internal static long HandleStr(uint op, string s, ulong h, bool hasHandle)
        {
            IntPtr alloc = IntPtr.Zero;
            try
            {
                FabrVal sv = Str(ref alloc, s);
                FabrVal[] args = hasHandle
                    ? new[] { new FabrVal { kind = 4, num = h }, sv }
                    : new[] { sv, new FabrVal { kind = 0 } };
                FabrVal r = Invoke(op, args);
                return r.kind == 4 ? (long)(ulong)r.num : -1L;
            }
            finally
            {
                if (alloc != IntPtr.Zero)
                {
                    Marshal.FreeHGlobal(alloc);
                }
            }
        }

        internal static void Parent(uint op, ulong h, Transform parent, bool stays)
        {
            FabrVal p = parent == null ? new FabrVal { kind = 0 } : new FabrVal { kind = 4, num = parent.handle };
            Invoke(op, new[]
            {
                new FabrVal { kind = 4, num = h },
                p,
                new FabrVal { kind = 1, num = stays ? 1.0 : 0.0 },
            });
        }

        internal static Vector3 VecPoint(uint op, ulong h, Vector3 v)
        {
            if (v == null)
            {
                v = new Vector3();
            }
            FabrVal r = Invoke(op, new[]
            {
                new FabrVal { kind = 4, num = h },
                new FabrVal { kind = 3, x = v.x, y = v.y, z = v.z },
            });
            return r.kind == 3 ? new Vector3((float)r.x, (float)r.y, (float)r.z) : new Vector3();
        }

        internal static double GetNumber(uint op)
        {
            FabrVal r = Invoke(op, Array.Empty<FabrVal>());
            return r.kind == 2 ? r.num : 0.0;
        }
    }

    public static class ScriptHost
    {
        private static readonly Dictionary<long, FabrBehaviour> Instances = new();
        private static long nextId = 1;
        private static Type behaviourType;

        private static void Bind(IntPtr host)
        {
            Native.Userdata = Marshal.ReadIntPtr(host, 0);
            Native.Call = Marshal.GetDelegateForFunctionPointer<FabrCallFn>(Marshal.ReadIntPtr(host, 8));
        }

        private static void EnsureType()
        {
            if (behaviourType != null)
            {
                return;
            }
            foreach (Type t in typeof(ScriptHost).Assembly.GetTypes())
            {
                if (t.IsSubclassOf(typeof(FabrBehaviour)) && !t.IsAbstract)
                {
                    behaviourType = t;
                    break;
                }
            }
        }

        [UnmanagedCallersOnly]
        public static long Create(IntPtr host, ulong objectHandle)
        {
            Bind(host);
            EnsureType();
            if (behaviourType == null)
            {
                return 0;
            }
            var behaviour = (FabrBehaviour)Activator.CreateInstance(behaviourType);
            behaviour.__go = new GameObject(objectHandle);
            long id = nextId++;
            Instances[id] = behaviour;
            return id;
        }

        [UnmanagedCallersOnly]
        public static void Awake(long id, IntPtr host, ulong objectHandle)
        {
            if (!Instances.TryGetValue(id, out FabrBehaviour behaviour))
            {
                return;
            }
            Bind(host);
            behaviour.Awake();
        }

        [UnmanagedCallersOnly]
        public static void OnDestroy(long id, IntPtr host, ulong objectHandle)
        {
            if (!Instances.TryGetValue(id, out FabrBehaviour behaviour))
            {
                return;
            }
            Bind(host);
            behaviour.OnDestroy();
        }

        [UnmanagedCallersOnly]
        public static void Start(long id, IntPtr host, ulong objectHandle)
        {
            if (!Instances.TryGetValue(id, out FabrBehaviour behaviour))
            {
                return;
            }
            Bind(host);
            Time.deltaTime = 0f;
            Time.time = (float)Native.GetNumber(15);
            behaviour.Start();
        }

        [UnmanagedCallersOnly]
        public static void FixedUpdate(long id, IntPtr host, ulong objectHandle, float dt)
        {
            if (!Instances.TryGetValue(id, out FabrBehaviour behaviour))
            {
                return;
            }
            Bind(host);
            Time.deltaTime = dt;
            Time.time = (float)Native.GetNumber(15);
            behaviour.FixedUpdate();
        }

        [UnmanagedCallersOnly]
        public static void Trigger(long id, IntPtr host, ulong objectHandle, ulong other, int entered)
        {
            if (!Instances.TryGetValue(id, out FabrBehaviour behaviour))
            {
                return;
            }
            Bind(host);
            var otherGo = new GameObject(other);
            if (entered != 0)
            {
                behaviour.OnTriggerEnter(otherGo);
            }
            else
            {
                behaviour.OnTriggerExit(otherGo);
            }
        }

        [UnmanagedCallersOnly]
        public static void Update(long id, IntPtr host, ulong objectHandle, float dt)
        {
            if (!Instances.TryGetValue(id, out FabrBehaviour behaviour))
            {
                return;
            }
            Bind(host);
            Time.deltaTime = dt;
            Time.time = (float)Native.GetNumber(15);
            behaviour.Update();
        }

        [UnmanagedCallersOnly]
        public static void Destroy(long id)
        {
            Instances.Remove(id);
        }
    }
}
