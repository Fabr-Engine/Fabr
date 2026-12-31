using System;
using System.Collections;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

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
        public static Vector3 up => new Vector3(0f, 1f, 0f);
        public static Vector3 down => new Vector3(0f, -1f, 0f);
        public static Vector3 left => new Vector3(-1f, 0f, 0f);
        public static Vector3 right => new Vector3(1f, 0f, 0f);
        public static Vector3 forward => new Vector3(0f, 0f, 1f);
        public static Vector3 back => new Vector3(0f, 0f, -1f);

        public float sqrMagnitude => x * x + y * y + z * z;
        public float magnitude => (float)Math.Sqrt(sqrMagnitude);
        public Vector3 normalized
        {
            get
            {
                float m = magnitude;
                return m > 1e-6f ? new Vector3(x / m, y / m, z / m) : zero;
            }
        }

        public void Set(float x, float y, float z) { this.x = x; this.y = y; this.z = z; }

        public void Normalize()
        {
            Vector3 n = normalized;
            x = n.x; y = n.y; z = n.z;
        }

        public static float Dot(Vector3 a, Vector3 b) => a.x * b.x + a.y * b.y + a.z * b.z;

        public static Vector3 Cross(Vector3 a, Vector3 b) =>
            new Vector3(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x);

        public static float Distance(Vector3 a, Vector3 b) => (a - b).magnitude;

        public static Vector3 Lerp(Vector3 a, Vector3 b, float t)
        {
            t = Mathf.Clamp01(t);
            return new Vector3(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, a.z + (b.z - a.z) * t);
        }

        public static Vector3 LerpUnclamped(Vector3 a, Vector3 b, float t) =>
            new Vector3(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, a.z + (b.z - a.z) * t);

        public static Vector3 MoveTowards(Vector3 a, Vector3 b, float maxDelta)
        {
            Vector3 d = b - a;
            float m = d.magnitude;
            if (m <= maxDelta || m == 0f)
            {
                return new Vector3(b.x, b.y, b.z);
            }
            return a + d / m * maxDelta;
        }

        public static Vector3 Min(Vector3 a, Vector3 b) =>
            new Vector3(Math.Min(a.x, b.x), Math.Min(a.y, b.y), Math.Min(a.z, b.z));

        public static Vector3 Max(Vector3 a, Vector3 b) =>
            new Vector3(Math.Max(a.x, b.x), Math.Max(a.y, b.y), Math.Max(a.z, b.z));

        public static Vector3 Scale(Vector3 a, Vector3 b) => new Vector3(a.x * b.x, a.y * b.y, a.z * b.z);

        public static Vector3 ClampMagnitude(Vector3 v, float maxLength)
        {
            float m = v.magnitude;
            return m > maxLength && m > 1e-6f ? v / m * maxLength : new Vector3(v.x, v.y, v.z);
        }

        public static float Angle(Vector3 a, Vector3 b)
        {
            float la = a.magnitude, lb = b.magnitude;
            if (la < 1e-6f || lb < 1e-6f)
            {
                return 0f;
            }
            double d = Math.Max(-1.0, Math.Min(1.0, Dot(a, b) / (la * lb)));
            return (float)(Math.Acos(d) * 180.0 / Math.PI);
        }

        public static Vector3 Project(Vector3 a, Vector3 b)
        {
            float d = Dot(b, b);
            return d < 1e-9f ? zero : b * (Dot(a, b) / d);
        }

        public static Vector3 Reflect(Vector3 direction, Vector3 normal) =>
            direction - normal * (2f * Dot(direction, normal));

        public static Vector3 operator +(Vector3 a, Vector3 b) => new Vector3(a.x + b.x, a.y + b.y, a.z + b.z);
        public static Vector3 operator -(Vector3 a, Vector3 b) => new Vector3(a.x - b.x, a.y - b.y, a.z - b.z);
        public static Vector3 operator -(Vector3 a) => new Vector3(-a.x, -a.y, -a.z);
        public static Vector3 operator *(Vector3 a, float d) => new Vector3(a.x * d, a.y * d, a.z * d);
        public static Vector3 operator *(float d, Vector3 a) => new Vector3(a.x * d, a.y * d, a.z * d);
        public static Vector3 operator *(Vector3 a, Vector3 b) => new Vector3(a.x * b.x, a.y * b.y, a.z * b.z);
        public static Vector3 operator /(Vector3 a, float d) => new Vector3(a.x / d, a.y / d, a.z / d);
        public static Vector3 operator /(Vector3 a, Vector3 b) => new Vector3(a.x / b.x, a.y / b.y, a.z / b.z);

        public static bool operator ==(Vector3 a, Vector3 b)
        {
            if (ReferenceEquals(a, b))
            {
                return true;
            }
            if (a is null || b is null)
            {
                return false;
            }
            return a.x == b.x && a.y == b.y && a.z == b.z;
        }

        public static bool operator !=(Vector3 a, Vector3 b) => !(a == b);

        public override bool Equals(object obj) => obj is Vector3 v && this == v;

        public override int GetHashCode() => HashCode.Combine(x, y, z);

        public override string ToString() => "(" + x + ", " + y + ", " + z + ")";
    }

    public class Vector2
    {
        public float x, y;

        public Vector2() { }

        public Vector2(float x, float y)
        {
            this.x = x;
            this.y = y;
        }

        public static Vector2 zero => new Vector2(0f, 0f);
        public static Vector2 one => new Vector2(1f, 1f);
        public static Vector2 up => new Vector2(0f, 1f);
        public static Vector2 down => new Vector2(0f, -1f);
        public static Vector2 left => new Vector2(-1f, 0f);
        public static Vector2 right => new Vector2(1f, 0f);

        public float sqrMagnitude => x * x + y * y;
        public float magnitude => (float)Math.Sqrt(sqrMagnitude);
        public Vector2 normalized
        {
            get
            {
                float m = magnitude;
                return m > 1e-6f ? new Vector2(x / m, y / m) : zero;
            }
        }

        public static float Dot(Vector2 a, Vector2 b) => a.x * b.x + a.y * b.y;
        public static float Distance(Vector2 a, Vector2 b) => (a - b).magnitude;
        public static Vector2 Lerp(Vector2 a, Vector2 b, float t)
        {
            t = Mathf.Clamp01(t);
            return new Vector2(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
        }

        public static Vector2 operator +(Vector2 a, Vector2 b) => new Vector2(a.x + b.x, a.y + b.y);
        public static Vector2 operator -(Vector2 a, Vector2 b) => new Vector2(a.x - b.x, a.y - b.y);
        public static Vector2 operator -(Vector2 a) => new Vector2(-a.x, -a.y);
        public static Vector2 operator *(Vector2 a, float d) => new Vector2(a.x * d, a.y * d);
        public static Vector2 operator *(float d, Vector2 a) => new Vector2(a.x * d, a.y * d);
        public static Vector2 operator /(Vector2 a, float d) => new Vector2(a.x / d, a.y / d);

        public override string ToString() => "(" + x + ", " + y + ")";
    }

    public class Quaternion
    {
        public float x, y, z, w;

        public Quaternion() { w = 1f; }

        public Quaternion(float x, float y, float z, float w)
        {
            this.x = x;
            this.y = y;
            this.z = z;
            this.w = w;
        }

        public static Quaternion identity => new Quaternion(0f, 0f, 0f, 1f);

        public static Quaternion Euler(float x, float y, float z) => Euler(new Vector3(x, y, z));

        public static Quaternion Euler(Vector3 euler)
        {
            float hx = euler.x * Mathf.Deg2Rad * 0.5f;
            float hy = euler.y * Mathf.Deg2Rad * 0.5f;
            float hz = euler.z * Mathf.Deg2Rad * 0.5f;
            Quaternion qx = new Quaternion((float)Math.Sin(hx), 0f, 0f, (float)Math.Cos(hx));
            Quaternion qy = new Quaternion(0f, (float)Math.Sin(hy), 0f, (float)Math.Cos(hy));
            Quaternion qz = new Quaternion(0f, 0f, (float)Math.Sin(hz), (float)Math.Cos(hz));
            return qy * (qx * qz);
        }

        public static Quaternion AngleAxis(float angleDegrees, Vector3 axis)
        {
            Vector3 n = axis.normalized;
            float half = angleDegrees * Mathf.Deg2Rad * 0.5f;
            float s = (float)Math.Sin(half);
            return new Quaternion(n.x * s, n.y * s, n.z * s, (float)Math.Cos(half));
        }

        public static Quaternion Inverse(Quaternion q)
        {
            float n = q.x * q.x + q.y * q.y + q.z * q.z + q.w * q.w;
            return n < 1e-12f ? identity : new Quaternion(-q.x / n, -q.y / n, -q.z / n, q.w / n);
        }

        public static Quaternion Normalize(Quaternion q)
        {
            float n = (float)Math.Sqrt(q.x * q.x + q.y * q.y + q.z * q.z + q.w * q.w);
            return n < 1e-12f ? identity : new Quaternion(q.x / n, q.y / n, q.z / n, q.w / n);
        }

        public static Quaternion Slerp(Quaternion a, Quaternion b, float t)
        {
            t = Mathf.Clamp01(t);
            float d = a.x * b.x + a.y * b.y + a.z * b.z + a.w * b.w;
            float bx = b.x, by = b.y, bz = b.z, bw = b.w;
            if (d < 0f)
            {
                d = -d;
                bx = -bx; by = -by; bz = -bz; bw = -bw;
            }
            if (d > 0.9995f)
            {
                return Normalize(new Quaternion(
                    a.x + (bx - a.x) * t, a.y + (by - a.y) * t, a.z + (bz - a.z) * t, a.w + (bw - a.w) * t));
            }
            double theta = Math.Acos(d);
            double s = Math.Sin(theta);
            double wa = Math.Sin((1.0 - t) * theta) / s;
            double wb = Math.Sin(t * theta) / s;
            return new Quaternion(
                (float)(a.x * wa + bx * wb),
                (float)(a.y * wa + by * wb),
                (float)(a.z * wa + bz * wb),
                (float)(a.w * wa + bw * wb));
        }

        public static Quaternion LookRotation(Vector3 forward)
        {
            if (forward == null || forward.sqrMagnitude < 1e-12f)
            {
                return identity;
            }
            forward = forward.normalized;
            Vector3 up = Math.Abs(Vector3.Dot(forward, Vector3.up)) > 0.999f ? Vector3.forward : Vector3.up;
            Vector3 right = Vector3.Cross(up, forward).normalized;
            Vector3 trueUp = Vector3.Cross(forward, right);
            float m00 = right.x, m01 = trueUp.x, m02 = forward.x;
            float m10 = right.y, m11 = trueUp.y, m12 = forward.y;
            float m20 = right.z, m21 = trueUp.z, m22 = forward.z;
            float tr = m00 + m11 + m22;
            float qx, qy, qz, qw;
            if (tr > 0f)
            {
                float s = (float)Math.Sqrt(tr + 1.0) * 2f;
                qw = 0.25f * s;
                qx = (m21 - m12) / s;
                qy = (m02 - m20) / s;
                qz = (m10 - m01) / s;
            }
            else if (m00 > m11 && m00 > m22)
            {
                float s = (float)Math.Sqrt(1.0 + m00 - m11 - m22) * 2f;
                qw = (m21 - m12) / s;
                qx = 0.25f * s;
                qy = (m01 + m10) / s;
                qz = (m02 + m20) / s;
            }
            else if (m11 > m22)
            {
                float s = (float)Math.Sqrt(1.0 + m11 - m00 - m22) * 2f;
                qw = (m02 - m20) / s;
                qx = (m01 + m10) / s;
                qy = 0.25f * s;
                qz = (m12 + m21) / s;
            }
            else
            {
                float s = (float)Math.Sqrt(1.0 + m22 - m00 - m11) * 2f;
                qw = (m10 - m01) / s;
                qx = (m02 + m20) / s;
                qy = (m12 + m21) / s;
                qz = 0.25f * s;
            }
            return new Quaternion(qx, qy, qz, qw);
        }

        public static Quaternion operator *(Quaternion a, Quaternion b) =>
            new Quaternion(
                a.w * b.x + a.x * b.w + a.y * b.z - a.z * b.y,
                a.w * b.y - a.x * b.z + a.y * b.w + a.z * b.x,
                a.w * b.z + a.x * b.y - a.y * b.x + a.z * b.w,
                a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z);

        public static Vector3 operator *(Quaternion q, Vector3 v)
        {
            float ux = q.x, uy = q.y, uz = q.z, s = q.w;
            float cx = uy * v.z - uz * v.y;
            float cy = uz * v.x - ux * v.z;
            float cz = ux * v.y - uy * v.x;
            float c2x = uy * cz - uz * cy;
            float c2y = uz * cx - ux * cz;
            float c2z = ux * cy - uy * cx;
            return new Vector3(
                v.x + 2f * (s * cx + c2x),
                v.y + 2f * (s * cy + c2y),
                v.z + 2f * (s * cz + c2z));
        }
    }

    public static class Mathf
    {
        public const float PI = (float)Math.PI;
        public const float Infinity = float.PositiveInfinity;
        public const float NegativeInfinity = float.NegativeInfinity;
        public const float Deg2Rad = PI / 180f;
        public const float Rad2Deg = 180f / PI;
        public const float Epsilon = 1e-6f;

        public static float Abs(float v) => Math.Abs(v);
        public static float Min(float a, float b) => Math.Min(a, b);
        public static float Max(float a, float b) => Math.Max(a, b);
        public static float Sin(float v) => (float)Math.Sin(v);
        public static float Cos(float v) => (float)Math.Cos(v);
        public static float Tan(float v) => (float)Math.Tan(v);
        public static float Asin(float v) => (float)Math.Asin(v);
        public static float Acos(float v) => (float)Math.Acos(v);
        public static float Atan(float v) => (float)Math.Atan(v);
        public static float Atan2(float y, float x) => (float)Math.Atan2(y, x);
        public static float Sqrt(float v) => (float)Math.Sqrt(v);
        public static float Pow(float f, float p) => (float)Math.Pow(f, p);
        public static float Exp(float v) => (float)Math.Exp(v);
        public static float Log(float v) => (float)Math.Log(v);
        public static float Log10(float v) => (float)Math.Log10(v);
        public static float Floor(float v) => (float)Math.Floor(v);
        public static float Ceil(float v) => (float)Math.Ceiling(v);
        public static float Round(float v) => (float)Math.Round(v, MidpointRounding.ToEven);
        public static float Sign(float v) => v >= 0f ? 1f : -1f;

        public static float Clamp(float v, float min, float max) => v < min ? min : (v > max ? max : v);
        public static float Clamp01(float v) => Clamp(v, 0f, 1f);
        public static float Lerp(float a, float b, float t) => a + (b - a) * Clamp01(t);
        public static float LerpUnclamped(float a, float b, float t) => a + (b - a) * t;
        public static float InverseLerp(float a, float b, float v) => a == b ? 0f : Clamp01((v - a) / (b - a));
        public static float MoveTowards(float current, float target, float maxDelta)
        {
            if (Math.Abs(target - current) <= maxDelta)
            {
                return target;
            }
            return current + Sign(target - current) * maxDelta;
        }
        public static float Repeat(float t, float length) => t - (float)Math.Floor(t / length) * length;
        public static float PingPong(float t, float length)
        {
            t = Repeat(t, length * 2f);
            return t > length ? length * 2f - t : t;
        }
        public static bool Approximately(float a, float b) =>
            Math.Abs(b - a) < Math.Max(1e-6f * Math.Max(Math.Abs(a), Math.Abs(b)), 8f * 1.401298E-45f);
        public static float SmoothStep(float from, float to, float t)
        {
            t = Clamp01(t);
            return from + (to - from) * t * t * (3f - 2f * t);
        }
    }

    public static class Random
    {
        private static System.Random rng = new System.Random(20261231);

        public static void InitState(int seed) => rng = new System.Random(seed);

        public static float value => (float)rng.NextDouble();

        public static float Range(float min, float max) => min + (float)rng.NextDouble() * (max - min);

        public static int Range(int min, int max) => min <= max ? rng.Next(min, max) : rng.Next(max, min);

        public static Vector2 insideUnitCircle
        {
            get
            {
                double angle = rng.NextDouble() * Math.PI * 2.0;
                double r = Math.Sqrt(rng.NextDouble());
                return new Vector2((float)(Math.Cos(angle) * r), (float)(Math.Sin(angle) * r));
            }
        }

        public static Vector3 onUnitSphere
        {
            get
            {
                float z = (float)rng.NextDouble() * 2f - 1f;
                double angle = rng.NextDouble() * Math.PI * 2.0;
                double r = Math.Sqrt(Math.Max(0.0, 1.0 - z * z));
                return new Vector3((float)(Math.Cos(angle) * r), (float)(Math.Sin(angle) * r), z);
            }
        }

        public static Vector3 insideUnitSphere => onUnitSphere * (float)Math.Pow(rng.NextDouble(), 1.0 / 3.0);
    }

    public enum KeyCode
    {
        Backspace = 8,
        Tab = 9,
        Return = 13,
        Escape = 27,
        Space = 32,
        Alpha0 = 48, Alpha1 = 49, Alpha2 = 50, Alpha3 = 51, Alpha4 = 52,
        Alpha5 = 53, Alpha6 = 54, Alpha7 = 55, Alpha8 = 56, Alpha9 = 57,
        A = 97, B = 98, C = 99, D = 100, E = 101, F = 102, G = 103, H = 104,
        I = 105, J = 106, K = 107, L = 108, M = 109, N = 110, O = 111, P = 112,
        Q = 113, R = 114, S = 115, T = 116, U = 117, V = 118, W = 119, X = 120,
        Y = 121, Z = 122,
        Delete = 127,
        UpArrow = 273, DownArrow = 274, RightArrow = 275, LeftArrow = 276,
        F1 = 282, F2 = 283, F3 = 284, F4 = 285, F5 = 286, F6 = 287,
        F7 = 288, F8 = 289, F9 = 290, F10 = 291, F11 = 292, F12 = 293,
        RightShift = 303, LeftShift = 304,
        RightControl = 305, LeftControl = 306,
        RightAlt = 307, LeftAlt = 308,
    }

    public static class Input
    {
        public static bool GetKey(KeyCode key) => Native.Key(51, (int)key);

        public static bool GetKeyDown(KeyCode key) => Native.Key(52, (int)key);

        public static bool GetKeyUp(KeyCode key) => Native.Key(53, (int)key);

        public static float GetAxis(string name) => (float)Native.NumStr(54, name);

        public static float GetAxisRaw(string name) => (float)Native.NumStr(55, name);

        public static bool anyKey => Native.Void0(56);

        public static bool anyKeyDown => Native.Void0(57);

        public static bool GetMouseButton(int button) => Native.Key(88, button);

        public static bool GetMouseButtonDown(int button) => Native.Key(89, button);

        public static bool GetMouseButtonUp(int button) => Native.Key(90, button);

        public static Vector3 mousePosition => Native.GetVec(91, 0UL);
    }

    public static class Time
    {
        public static float deltaTime;
        public static float time;
        public static float fixedDeltaTime;
        public static float fixedTime;
        public static float unscaledDeltaTime;
        public static float unscaledTime;
        public static int frameCount;
        public static float realtimeSinceStartup;

        public static float timeScale
        {
            get => (float)Native.GetNumber(48);
            set => Native.SetNum(47, value);
        }

        public static float maximumDeltaTime
        {
            get => (float)Native.GetNumber(75);
            set => Native.SetNum(74, value);
        }

        internal static void Refresh()
        {
            deltaTime = (float)Native.GetNumber(14);
            time = (float)Native.GetNumber(15);
            fixedDeltaTime = (float)Native.GetNumber(43);
            fixedTime = (float)Native.GetNumber(44);
            unscaledDeltaTime = (float)Native.GetNumber(45);
            unscaledTime = (float)Native.GetNumber(46);
            frameCount = (int)Native.GetNumber(49);
            realtimeSinceStartup = (float)Native.GetNumber(50);
        }
    }

    public static class Debug
    {
        public static void Log(object message) => Native.Log(message?.ToString() ?? "");
        public static void LogWarning(object message) => Log(message);
        public static void LogError(object message) => Log(message);

        public static void Assert(bool condition, object message = null)
        {
            if (!condition)
            {
                Native.Log("[assert] " + (message?.ToString() ?? "assertion failed"));
            }
        }
    }

    public class Color
    {
        public float r, g, b, a;

        public Color() { a = 1f; }

        public Color(float r, float g, float b, float a = 1f)
        {
            this.r = r;
            this.g = g;
            this.b = b;
            this.a = a;
        }

        public static Color white => new Color(1f, 1f, 1f, 1f);
        public static Color black => new Color(0f, 0f, 0f, 1f);
        public static Color red => new Color(1f, 0f, 0f, 1f);
        public static Color green => new Color(0f, 1f, 0f, 1f);
        public static Color blue => new Color(0f, 0f, 1f, 1f);
        public static Color yellow => new Color(1f, 0.92f, 0.016f, 1f);
        public static Color cyan => new Color(0f, 1f, 1f, 1f);
        public static Color magenta => new Color(1f, 0f, 1f, 1f);
        public static Color gray => new Color(0.5f, 0.5f, 0.5f, 1f);
        public static Color clear => new Color(0f, 0f, 0f, 0f);

        public static Color Lerp(Color x, Color y, float t)
        {
            t = Mathf.Clamp01(t);
            return new Color(x.r + (y.r - x.r) * t, x.g + (y.g - x.g) * t, x.b + (y.b - x.b) * t, x.a + (y.a - x.a) * t);
        }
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

        public int layer
        {
            get => (int)Native.Number1(100, handle);
            set => Native.VoidNum(99, handle, value);
        }

        public bool activeSelf => Native.Bool1(23, handle);

        public bool activeInHierarchy => Native.Bool1(24, handle);

        public void SetActive(bool value) => Native.VoidBool(22, handle, value);

        public bool SetScript(string path)
        {
            Native.VoidStr(104, handle, path);
            return true;
        }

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
            if (typeof(T) == typeof(MeshRenderer))
            {
                return (T)(object)new MeshRenderer(handle);
            }
            if (typeof(T) == typeof(SpriteRenderer))
            {
                return (T)(object)new SpriteRenderer(handle);
            }
            if (typeof(T) == typeof(Camera))
            {
                return (T)(object)new Camera(handle);
            }
            if (typeof(T) == typeof(Light))
            {
                return (T)(object)new Light(handle);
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
            if (typeof(T) == typeof(MeshRenderer))
            {
                return (T)(object)new MeshRenderer(handle);
            }
            if (typeof(T) == typeof(SpriteRenderer))
            {
                return (T)(object)new SpriteRenderer(handle);
            }
            if (typeof(T) == typeof(Camera))
            {
                return (T)(object)new Camera(handle);
            }
            if (typeof(T) == typeof(Light))
            {
                return (T)(object)new Light(handle);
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

        public Vector3 velocity
        {
            get => Native.GetVec(77, handle);
            set => Native.SetVec(76, handle, value);
        }

        public void AddForce(Vector3 force)
        {
            if (force != null)
            {
                Native.SetVec(78, handle, force);
            }
        }
    }

    public class BoxCollider : Component
    {
        internal BoxCollider(ulong handle) : base(handle) { }
    }

    public class SphereCollider : Component
    {
        internal SphereCollider(ulong handle) : base(handle) { }
    }

    public class Camera : Component
    {
        internal Camera(ulong handle) : base(handle) { }

        public static Camera main
        {
            get
            {
                long h = Native.Handle1(79, 0);
                return h < 0 ? null : new Camera((ulong)h);
            }
        }

        public float fieldOfView
        {
            get => (float)Native.Number1(81, handle);
            set => Native.VoidNum(80, handle, value);
        }

        public bool orthographic
        {
            get => Native.Bool1(83, handle);
            set => Native.VoidBool(82, handle, value);
        }
    }

    public class Light : Component
    {
        internal Light(ulong handle) : base(handle) { }

        public Vector3 color
        {
            get => Native.GetVec(85, handle);
            set
            {
                if (value == null)
                {
                    value = Vector3.one;
                }
                Native.SetVec(84, handle, new Vector3(Math.Max(0f, value.x), Math.Max(0f, value.y), Math.Max(0f, value.z)));
            }
        }

        public float intensity
        {
            get => (float)Native.Number1(87, handle);
            set => Native.VoidNum(86, handle, value);
        }
    }

    public class MeshRenderer : Component
    {
        internal MeshRenderer(ulong handle) : base(handle) { }

        public string mesh
        {
            get => Native.Str1(60, handle);
            set => Native.VoidStr(59, handle, value);
        }

        public Vector3 color
        {
            get => Native.GetVec(62, handle);
            set
            {
                if (value == null)
                {
                    value = Vector3.one;
                }
                Native.SetVec(61, handle, new Vector3(Math.Max(0f, value.x), Math.Max(0f, value.y), Math.Max(0f, value.z)));
            }
        }

        public float metallic
        {
            get => (float)Native.Number1(72, handle);
            set => Native.VoidNum(63, handle, value);
        }

        public float roughness
        {
            get => (float)Native.Number1(73, handle);
            set => Native.VoidNum(64, handle, value);
        }

        public string texture
        {
            get => Native.Str1(66, handle);
            set => Native.VoidOptStr(65, handle, value);
        }

        public string shader
        {
            get => Native.Str1(68, handle);
            set => Native.VoidStr(67, handle, value);
        }
    }

    public class SpriteRenderer : Component
    {
        internal SpriteRenderer(ulong handle) : base(handle) { }

        public string texture
        {
            set => Native.VoidOptStr(69, handle, value);
        }

        public Vector3 color
        {
            set
            {
                if (value == null)
                {
                    value = Vector3.one;
                }
                Native.SetVec(70, handle, value);
            }
        }

        public void SetSize(float width, float height) => Native.VoidNums(71, handle, width, height);
    }

    public class Transform
    {
        internal ulong handle;

        internal Transform(ulong handle)
        {
            this.handle = handle;
        }

        public GameObject gameObject => new GameObject(handle);

        public Transform transform => this;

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

        public Vector3 lossyScale => Native.GetVec(107, handle);

        public Vector3 TransformDirection(Vector3 direction) => Native.VecPoint(108, handle, direction);

        public Vector3 InverseTransformDirection(Vector3 direction) => Native.VecPoint(109, handle, direction);

        public bool IsChildOf(Transform parent) => Native.Bool2Handle(110, handle, parent == null ? 0UL : parent.handle);

        public void DetachChildren() => Native.Void1(111, handle);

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

    public class WaitForSeconds
    {
        internal float seconds;

        public WaitForSeconds(float seconds)
        {
            this.seconds = seconds;
        }
    }

    public sealed class WaitForFixedUpdate
    {
    }

    public sealed class WaitForEndOfFrame
    {
    }

    public class WaitUntil
    {
        internal Func<bool> predicate;

        public WaitUntil(Func<bool> predicate)
        {
            this.predicate = predicate;
        }
    }

    public class WaitWhile
    {
        internal Func<bool> predicate;

        public WaitWhile(Func<bool> predicate)
        {
            this.predicate = predicate;
        }
    }

    public class Coroutine
    {
        internal long token;
    }

    public abstract class FabrBehaviour
    {
        internal GameObject __go;
        internal long __id;

        public GameObject gameObject => __go;

        public Transform transform => __go.transform;

        public Coroutine StartCoroutine(IEnumerator routine) => ScriptHost.StartCoroutine(__id, routine);

        public void StopCoroutine(Coroutine routine) => ScriptHost.StopCoroutine(__id, routine);

        public void StopAllCoroutines() => ScriptHost.StopAllCoroutines(__id);

        public virtual void Awake() { }

        public virtual void OnEnable() { }

        public virtual void Start() { }

        public virtual void LateUpdate() { }

        public virtual void OnDisable() { }

        public virtual void FixedUpdate() { }

        public virtual void Update() { }

        public virtual void OnTriggerEnter(GameObject other) { }

        public virtual void OnTriggerStay(GameObject other) { }

        public virtual void OnTriggerExit(GameObject other) { }

        public virtual void OnCollisionEnter(GameObject other) { }

        public virtual void OnCollisionStay(GameObject other) { }

        public virtual void OnCollisionExit(GameObject other) { }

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

        public static GameObject InstantiatePrefab(string path) => InstantiatePrefab(path, null, null);

        public static GameObject InstantiatePrefab(string path, Vector3 position, Vector3 rotation)
        {
            if (!Native.InstantiatePrefab(path, position, rotation, out ulong h))
            {
                return null;
            }
            return new GameObject(h);
        }

        public static void Destroy(GameObject obj)
        {
            if (obj != null)
            {
                Native.Destroy(obj.handle);
            }
        }

        public static void DontDestroyOnLoad(GameObject obj)
        {
            if (obj != null)
            {
                Native.DontDestroy(obj.handle);
            }
        }
    }

    public static class SceneManager
    {
        public static bool LoadScene(string path) => Native.LoadScene(path, false);

        public static bool LoadSceneAdditive(string path) => Native.LoadScene(path, true);
    }

    public class RaycastHit
    {
        public GameObject gameObject;
        public Vector3 point;
        public Vector3 normal;
        public float distance;
    }

    public static class Physics
    {
        public static bool Raycast(Vector3 origin, Vector3 direction, out GameObject other, float maxDistance = 1000f, int layerMask = ~0)
        {
            if (Native.Raycast(origin, direction, maxDistance, layerMask, out ulong h))
            {
                other = new GameObject(h);
                return true;
            }
            other = null;
            return false;
        }

        public static bool Raycast(Vector3 origin, Vector3 direction, float maxDistance = 1000f, int layerMask = ~0)
        {
            return Native.Raycast(origin, direction, maxDistance, layerMask, out _);
        }

        public static bool Raycast(Vector3 origin, Vector3 direction, out RaycastHit hit, float maxDistance = 1000f, int layerMask = ~0)
        {
            if (!Native.Raycast(origin, direction, maxDistance, layerMask, out ulong h))
            {
                hit = null;
                return false;
            }
            hit = new RaycastHit
            {
                gameObject = new GameObject(h),
                point = Native.GetVec(92, 0UL),
                normal = Native.GetVec(93, 0UL),
                distance = (float)Native.GetNumber(94),
            };
            return true;
        }

        public static RaycastHit[] RaycastAll(Vector3 origin, Vector3 direction, float maxDistance = 1000f, int layerMask = ~0)
        {
            int count = Native.RaycastAllCount(origin, direction, maxDistance, layerMask);
            RaycastHit[] hits = new RaycastHit[count];
            for (int i = 0; i < count; i++)
            {
                hits[i] = new RaycastHit
                {
                    gameObject = new GameObject(Native.RaycastAllGet(i)),
                    point = Native.GetVecArg(101, i),
                    normal = Native.GetVecArg(102, i),
                    distance = (float)Native.GetNumberArg(103, i),
                };
            }
            return hits;
        }

        public static Vector3 gravity
        {
            get => Native.Vec0(113);
            set => Native.SetVec3(112, value);
        }

        public static GameObject[] OverlapSphere(Vector3 center, float radius, int layerMask = ~0)
        {
            int count = Native.OverlapSphereCount(center, radius, layerMask);
            GameObject[] list = new GameObject[count];
            for (int i = 0; i < count; i++)
            {
                list[i] = new GameObject(Native.OverlapSphereGet(i));
            }
            return list;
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
                int rc = Call(Userdata, op, arr, (uint)(args?.Length ?? 0), outPtr);
                if (rc != 0)
                {
                    // The bridge only writes the output value on success.
                    return new FabrVal { kind = 0 };
                }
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

        internal static bool InstantiatePrefab(string path, Vector3 position, Vector3 rotation, out ulong handle)
        {
            IntPtr alloc = IntPtr.Zero;
            try
            {
                FabrVal sv = Str(ref alloc, path);
                FabrVal pv = position == null
                    ? new FabrVal { kind = 0 }
                    : new FabrVal { kind = 3, x = position.x, y = position.y, z = position.z };
                FabrVal rv = rotation == null
                    ? new FabrVal { kind = 0 }
                    : new FabrVal { kind = 3, x = rotation.x, y = rotation.y, z = rotation.z };
                FabrVal r = Invoke(58, new[] { sv, pv, rv });
                handle = r.kind == 4 ? (ulong)r.num : 0UL;
                return r.kind == 4;
            }
            finally
            {
                if (alloc != IntPtr.Zero)
                {
                    Marshal.FreeHGlobal(alloc);
                }
            }
        }

        internal static bool LoadScene(string path, bool additive)
        {
            IntPtr alloc = IntPtr.Zero;
            try
            {
                FabrVal sv = Str(ref alloc, path);
                FabrVal r = Invoke(105, new[]
                {
                    sv,
                    new FabrVal { kind = 1, num = additive ? 1.0 : 0.0 },
                });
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

        internal static void DontDestroy(ulong h)
        {
            Invoke(106, new[] { new FabrVal { kind = 4, num = h } });
        }

        internal static void Destroy(ulong h)
        {
            Invoke(13, new[] { new FabrVal { kind = 4, num = h } });
        }

        internal static bool Raycast(Vector3 origin, Vector3 direction, float maxDistance, int layerMask, out ulong handle)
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
                new FabrVal { kind = 2, num = (uint)layerMask },
            });
            handle = r.kind == 4 ? (ulong)r.num : 0UL;
            return r.kind == 4;
        }

        internal static Vector3 GetVecArg(uint op, int arg)
        {
            FabrVal r = Invoke(op, new[] { new FabrVal { kind = 2, num = arg } });
            return r.kind == 3 ? new Vector3((float)r.x, (float)r.y, (float)r.z) : new Vector3();
        }

        internal static double GetNumberArg(uint op, int arg)
        {
            FabrVal r = Invoke(op, new[] { new FabrVal { kind = 2, num = arg } });
            return r.kind == 2 ? r.num : 0.0;
        }

        internal static int RaycastAllCount(Vector3 origin, Vector3 direction, float maxDistance, int layerMask)
        {
            if (origin == null)
            {
                origin = new Vector3();
            }
            if (direction == null)
            {
                direction = new Vector3();
            }
            FabrVal r = Invoke(95, new[]
            {
                new FabrVal { kind = 3, x = origin.x, y = origin.y, z = origin.z },
                new FabrVal { kind = 3, x = direction.x, y = direction.y, z = direction.z },
                new FabrVal { kind = 2, num = maxDistance },
                new FabrVal { kind = 2, num = (uint)layerMask },
            });
            return r.kind == 2 ? (int)r.num : 0;
        }

        internal static ulong RaycastAllGet(int index)
        {
            FabrVal r = Invoke(96, new[] { new FabrVal { kind = 2, num = index } });
            return r.kind == 4 ? (ulong)r.num : 0UL;
        }

        internal static int OverlapSphereCount(Vector3 center, float radius, int layerMask)
        {
            if (center == null)
            {
                center = new Vector3();
            }
            FabrVal r = Invoke(97, new[]
            {
                new FabrVal { kind = 3, x = center.x, y = center.y, z = center.z },
                new FabrVal { kind = 2, num = radius },
                new FabrVal { kind = 2, num = (uint)layerMask },
            });
            return r.kind == 2 ? (int)r.num : 0;
        }

        internal static ulong OverlapSphereGet(int index)
        {
            FabrVal r = Invoke(98, new[] { new FabrVal { kind = 2, num = index } });
            return r.kind == 4 ? (ulong)r.num : 0UL;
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

        internal static string Str1(uint op, ulong h)
        {
            FabrVal r = Invoke(op, new[] { new FabrVal { kind = 4, num = h } });
            if (r.kind != 5 || r.ptr == IntPtr.Zero || r.len == 0)
            {
                return "";
            }
            byte[] buf = new byte[r.len];
            Marshal.Copy(r.ptr, buf, 0, (int)r.len);
            return Encoding.UTF8.GetString(buf);
        }

        internal static void VoidStr(uint op, ulong h, string s)
        {
            IntPtr alloc = IntPtr.Zero;
            try
            {
                FabrVal sv = Str(ref alloc, s);
                Invoke(op, new[] { new FabrVal { kind = 4, num = h }, sv });
            }
            finally
            {
                if (alloc != IntPtr.Zero)
                {
                    Marshal.FreeHGlobal(alloc);
                }
            }
        }

        internal static void VoidOptStr(uint op, ulong h, string s)
        {
            IntPtr alloc = IntPtr.Zero;
            try
            {
                FabrVal sv = string.IsNullOrEmpty(s) ? new FabrVal { kind = 0 } : Str(ref alloc, s);
                Invoke(op, new[] { new FabrVal { kind = 4, num = h }, sv });
            }
            finally
            {
                if (alloc != IntPtr.Zero)
                {
                    Marshal.FreeHGlobal(alloc);
                }
            }
        }

        internal static void VoidNum(uint op, ulong h, double v)
        {
            Invoke(op, new[] { new FabrVal { kind = 4, num = h }, new FabrVal { kind = 2, num = v } });
        }

        internal static void VoidNums(uint op, ulong h, double a, double b)
        {
            Invoke(op, new[]
            {
                new FabrVal { kind = 4, num = h },
                new FabrVal { kind = 2, num = a },
                new FabrVal { kind = 2, num = b },
            });
        }

        internal static bool Bool2Handle(uint op, ulong h, ulong other)
        {
            FabrVal r = Invoke(op, new[] { new FabrVal { kind = 4, num = h }, new FabrVal { kind = 4, num = other } });
            return r.kind == 1 && r.num != 0.0;
        }

        internal static void Void1(uint op, ulong h)
        {
            Invoke(op, new[] { new FabrVal { kind = 4, num = h } });
        }

        internal static Vector3 Vec0(uint op)
        {
            FabrVal r = Invoke(op, Array.Empty<FabrVal>());
            return r.kind == 3 ? new Vector3((float)r.x, (float)r.y, (float)r.z) : new Vector3();
        }

        internal static void SetVec3(uint op, Vector3 v)
        {
            if (v == null)
            {
                v = new Vector3();
            }
            Invoke(op, new[] { new FabrVal { kind = 3, x = v.x, y = v.y, z = v.z } });
        }

        internal static bool Key(uint op, int key)
        {
            FabrVal r = Invoke(op, new[] { new FabrVal { kind = 2, num = key } });
            return r.kind == 1 && r.num != 0.0;
        }

        internal static bool Void0(uint op)
        {
            FabrVal r = Invoke(op, Array.Empty<FabrVal>());
            return r.kind == 1 && r.num != 0.0;
        }

        internal static double NumStr(uint op, string s)
        {
            IntPtr alloc = IntPtr.Zero;
            try
            {
                FabrVal sv = Str(ref alloc, s);
                FabrVal r = Invoke(op, new[] { sv });
                return r.kind == 2 ? r.num : 0.0;
            }
            finally
            {
                if (alloc != IntPtr.Zero)
                {
                    Marshal.FreeHGlobal(alloc);
                }
            }
        }

        internal static void SetNum(uint op, double v)
        {
            Invoke(op, new[] { new FabrVal { kind = 2, num = v } });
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
        private sealed class CoroutineState
        {
            public Coroutine handle;
            public readonly List<IEnumerator> Stack = new();
            public float WaitSeconds;
            public bool WaitingFrame;
            public bool WaitingFixed;
            public object Conditional;
            public int LastFrame = int.MinValue;
            public float LastFixed = float.NaN;
            public bool Done;
        }
        private static readonly Dictionary<long, List<CoroutineState>> Coroutines = new();
        private static long nextCoroutineToken = 1;
        private static long nextId = 1;
        private static Type behaviourType;
        private static readonly System.Collections.Concurrent.BlockingCollection<Action> Work =
            new(new System.Collections.Concurrent.ConcurrentQueue<Action>());
        private static Thread worker;

        // All script hooks run on a thread created by the .NET runtime. CoreCLR's signal handler
        // cannot translate a hardware fault (e.g. NullReferenceException) on a thread it did not
        // create, so foreign-thread entry points marshal the call here and wait for it.
        private static readonly object WorkerGate = new object();

        private static void EnsureWorker()
        {
            lock (WorkerGate)
            {
                if (worker != null)
                {
                    return;
                }
                worker = new Thread(() =>
                {
                    foreach (Action action in Work.GetConsumingEnumerable())
                    {
                        try
                        {
                            action();
                        }
                        catch (Exception ex)
                        {
                            Debug.Log("[csharp exception] " + ex.GetType().Name + ": " + ex.Message);
                        }
                    }
                });
                worker.IsBackground = true;
                worker.Name = "FabrScriptHost";
                worker.Start();
            }
        }

        private static void Run(Action action)
        {
            if (worker == null)
            {
                EnsureWorker();
            }
            if (Thread.CurrentThread == worker)
            {
                action();
                return;
            }
            using ManualResetEventSlim done = new ManualResetEventSlim(false);
            Work.Add(() =>
            {
                try
                {
                    action();
                }
                catch (Exception ex)
                {
                    Exception inner = ex is System.Reflection.TargetInvocationException tie && tie.InnerException != null
                        ? tie.InnerException
                        : ex;
                    // Log while the native caller is still blocked, so its host pointer is valid.
                    Debug.Log("[csharp exception] " + inner.GetType().Name + ": " + inner.Message);
                }
                finally
                {
                    done.Set();
                }
            });
            done.Wait();
        }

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
            long created = 0;
            Run(() =>
            {
                Bind(host);
                EnsureType();
                if (behaviourType == null)
                {
                    return;
                }
                var behaviour = (FabrBehaviour)Activator.CreateInstance(behaviourType);
                behaviour.__go = new GameObject(objectHandle);
                long id = nextId++;
                behaviour.__id = id;
                Instances[id] = behaviour;
                created = id;
            });
            return created;
        }

        internal static Coroutine StartCoroutine(long owner, IEnumerator routine)
        {
            if (routine == null)
            {
                return null;
            }
            var state = new CoroutineState { handle = new Coroutine() };
            state.handle.token = nextCoroutineToken++;
            state.Stack.Add(routine);
            if (!Coroutines.TryGetValue(owner, out List<CoroutineState> list))
            {
                list = new List<CoroutineState>();
                Coroutines[owner] = list;
            }
            list.Add(state);
            state.LastFrame = Time.frameCount;
            state.LastFixed = Time.fixedTime;
            StepCoroutine(state);
            return state.handle;
        }

        internal static void StopCoroutine(long owner, Coroutine routine)
        {
            if (routine == null || !Coroutines.TryGetValue(owner, out List<CoroutineState> list))
            {
                return;
            }
            foreach (CoroutineState state in list)
            {
                if (state.handle.token == routine.token)
                {
                    state.Done = true;
                }
            }
        }

        internal static void StopAllCoroutines(long owner)
        {
            if (!Coroutines.TryGetValue(owner, out List<CoroutineState> list))
            {
                return;
            }
            foreach (CoroutineState state in list)
            {
                state.Done = true;
            }
            Coroutines.Remove(owner);
        }

        private static void StepCoroutine(CoroutineState state)
        {
            while (!state.Done && state.Stack.Count > 0)
            {
                IEnumerator top = state.Stack[state.Stack.Count - 1];
                bool moved;
                try
                {
                    moved = top.MoveNext();
                }
                catch (Exception ex)
                {
                    Debug.Log("[csharp exception] " + ex.GetType().Name + ": " + ex.Message);
                    state.Done = true;
                    return;
                }
                if (!moved)
                {
                    state.Stack.RemoveAt(state.Stack.Count - 1);
                    continue;
                }
                object current = top.Current;
                if (current is IEnumerator nested)
                {
                    state.Stack.Add(nested);
                    continue;
                }
                if (current is WaitForSeconds waitSeconds)
                {
                    state.WaitSeconds = waitSeconds.seconds;
                    return;
                }
                if (current is WaitForFixedUpdate)
                {
                    state.WaitingFixed = true;
                    return;
                }
                if (current is WaitUntil || current is WaitWhile)
                {
                    state.Conditional = current;
                    return;
                }
                // null, WaitForEndOfFrame and unknown values resume on the next frame.
                state.WaitingFrame = true;
                return;
            }
            if (state.Stack.Count == 0)
            {
                state.Done = true;
            }
        }

        private static void TickCoroutines(long owner, float dt, bool fixedTick)
        {
            if (!Coroutines.TryGetValue(owner, out List<CoroutineState> list))
            {
                return;
            }
            for (int i = 0; i < list.Count; i++)
            {
                CoroutineState state = list[i];
                if (state.Done)
                {
                    continue;
                }
                if (fixedTick)
                {
                    if (!state.WaitingFixed || state.LastFixed == Time.fixedTime)
                    {
                        continue;
                    }
                    state.WaitingFixed = false;
                    state.LastFixed = Time.fixedTime;
                    state.LastFrame = Time.frameCount;
                }
                else
                {
                    if (state.WaitingFixed || state.LastFrame == Time.frameCount)
                    {
                        continue;
                    }
                    state.LastFrame = Time.frameCount;
                    if (state.WaitingFrame)
                    {
                        state.WaitingFrame = false;
                    }
                    else if (state.WaitSeconds > 0f)
                    {
                        state.WaitSeconds -= dt;
                        if (state.WaitSeconds > 0f)
                        {
                            continue;
                        }
                    }
                    else if (state.Conditional != null)
                    {
                        bool ready;
                        try
                        {
                            ready = state.Conditional is WaitUntil until
                                ? until.predicate == null || until.predicate()
                                : state.Conditional is not WaitWhile waitWhile
                                    || waitWhile.predicate == null
                                    || !waitWhile.predicate();
                        }
                        catch (Exception ex)
                        {
                            Debug.Log("[csharp exception] " + ex.GetType().Name + ": " + ex.Message);
                            state.Done = true;
                            continue;
                        }
                        if (!ready)
                        {
                            continue;
                        }
                        state.Conditional = null;
                    }
                }
                if (fixedTick && state.Conditional != null)
                {
                    continue;
                }
                StepCoroutine(state);
            }
            list.RemoveAll(s => s.Done);
        }

        private static void Safe(Action action)
        {
            try
            {
                action();
            }
            catch (Exception ex)
            {
                Debug.Log("[csharp exception] " + ex.GetType().Name + ": " + ex.Message);
            }
        }

        [UnmanagedCallersOnly]
        public static void Awake(long id, IntPtr host, ulong objectHandle)
        {
            Run(() =>
            {
                if (!Instances.TryGetValue(id, out FabrBehaviour behaviour))
                {
                    return;
                }
                Bind(host);
                Safe(() => behaviour.Awake());
            });
        }

        [UnmanagedCallersOnly]
        public static void OnEnable(long id, IntPtr host, ulong objectHandle)
        {
            Run(() =>
            {
                if (!Instances.TryGetValue(id, out FabrBehaviour behaviour))
                {
                    return;
                }
                Bind(host);
                Safe(() => behaviour.OnEnable());
            });
        }

        [UnmanagedCallersOnly]
        public static void OnDisable(long id, IntPtr host, ulong objectHandle)
        {
            Run(() =>
            {
                if (!Instances.TryGetValue(id, out FabrBehaviour behaviour))
                {
                    return;
                }
                Bind(host);
                StopAllCoroutines(id);
                Safe(() => behaviour.OnDisable());
            });
        }

        [UnmanagedCallersOnly]
        public static void OnDestroy(long id, IntPtr host, ulong objectHandle)
        {
            Run(() =>
            {
                if (!Instances.TryGetValue(id, out FabrBehaviour behaviour))
                {
                    return;
                }
                Bind(host);
                StopAllCoroutines(id);
                Safe(() => behaviour.OnDestroy());
            });
        }

        [UnmanagedCallersOnly]
        public static void Start(long id, IntPtr host, ulong objectHandle)
        {
            Run(() =>
            {
                if (!Instances.TryGetValue(id, out FabrBehaviour behaviour))
                {
                    return;
                }
                Bind(host);
                Time.Refresh();
                Safe(() => behaviour.Start());
            });
        }

        [UnmanagedCallersOnly]
        public static void FixedUpdate(long id, IntPtr host, ulong objectHandle, float dt)
        {
            Run(() =>
            {
                if (!Instances.TryGetValue(id, out FabrBehaviour behaviour))
                {
                    return;
                }
                Bind(host);
                Time.Refresh();
                Safe(() =>
                {
                    behaviour.FixedUpdate();
                    TickCoroutines(id, dt, true);
                });
            });
        }

        [UnmanagedCallersOnly]
        public static void LateUpdate(long id, IntPtr host, ulong objectHandle, float dt)
        {
            Run(() =>
            {
                if (!Instances.TryGetValue(id, out FabrBehaviour behaviour))
                {
                    return;
                }
                Bind(host);
                Time.Refresh();
                Safe(() => behaviour.LateUpdate());
            });
        }

        [UnmanagedCallersOnly]
        public static void Trigger(long id, IntPtr host, ulong objectHandle, ulong other, int kind)
        {
            Run(() =>
            {
                if (!Instances.TryGetValue(id, out FabrBehaviour behaviour))
                {
                    return;
                }
                Bind(host);
                var otherGo = new GameObject(other);
                if (kind == 0)
                {
                    Safe(() => behaviour.OnTriggerEnter(otherGo));
                }
                else if (kind == 1)
                {
                    Safe(() => behaviour.OnTriggerExit(otherGo));
                }
                else
                {
                    Safe(() => behaviour.OnTriggerStay(otherGo));
                }
            });
        }

        [UnmanagedCallersOnly]
        public static void Collision(long id, IntPtr host, ulong objectHandle, ulong other, int kind)
        {
            Run(() =>
            {
                if (!Instances.TryGetValue(id, out FabrBehaviour behaviour))
                {
                    return;
                }
                Bind(host);
                var otherGo = new GameObject(other);
                if (kind == 0)
                {
                    Safe(() => behaviour.OnCollisionEnter(otherGo));
                }
                else if (kind == 1)
                {
                    Safe(() => behaviour.OnCollisionExit(otherGo));
                }
                else
                {
                    Safe(() => behaviour.OnCollisionStay(otherGo));
                }
            });
        }

        [UnmanagedCallersOnly]
        public static void Update(long id, IntPtr host, ulong objectHandle, float dt)
        {
            Run(() =>
            {
                if (!Instances.TryGetValue(id, out FabrBehaviour behaviour))
                {
                    return;
                }
                Bind(host);
                Time.Refresh();
                Safe(() =>
                {
                    behaviour.Update();
                    TickCoroutines(id, dt, false);
                });
            });
        }

        [UnmanagedCallersOnly]
        public static void Destroy(long id)
        {
            Run(() =>
            {
                Coroutines.Remove(id);
                Instances.Remove(id);
            });
        }
    }
}
