local F = _fabr

-- Vector3 -------------------------------------------------------------------

local V3 = {}
local v3mt = {}
local function vec(x, y, z)
  return setmetatable({ x = x or 0, y = y or 0, z = z or 0 }, v3mt)
end
v3mt.__index = function(v, k)
  if k == "magnitude" then
    return math.sqrt(v.x * v.x + v.y * v.y + v.z * v.z)
  elseif k == "sqrMagnitude" then
    return v.x * v.x + v.y * v.y + v.z * v.z
  elseif k == "normalized" then
    local m = math.sqrt(v.x * v.x + v.y * v.y + v.z * v.z)
    if m > 1e-6 then
      return vec(v.x / m, v.y / m, v.z / m)
    end
    return vec(0, 0, 0)
  end
  return V3[k]
end
v3mt.__add = function(a, b) return vec(a.x + b.x, a.y + b.y, a.z + b.z) end
v3mt.__sub = function(a, b) return vec(a.x - b.x, a.y - b.y, a.z - b.z) end
v3mt.__mul = function(a, b)
  if type(b) == "number" then
    return vec(a.x * b, a.y * b, a.z * b)
  elseif type(a) == "number" then
    return vec(a * b.x, a * b.y, a * b.z)
  end
  return vec(a.x * b.x, a.y * b.y, a.z * b.z)
end
v3mt.__div = function(a, b)
  if type(b) == "number" then
    return vec(a.x / b, a.y / b, a.z / b)
  end
  return vec(a.x / b.x, a.y / b.y, a.z / b.z)
end
v3mt.__unm = function(a) return vec(-a.x, -a.y, -a.z) end
v3mt.__eq = function(a, b)
  return a.x == b.x and a.y == b.y and a.z == b.z
end
v3mt.__tostring = function(v)
  return "(" .. v.x .. ", " .. v.y .. ", " .. v.z .. ")"
end
setmetatable(V3, {
  __call = function(_, x, y, z) return vec(x, y, z) end,
})
Vector3 = V3
V3.zero = vec(0, 0, 0)
V3.one = vec(1, 1, 1)
V3.up = vec(0, 1, 0)
V3.down = vec(0, -1, 0)
V3.left = vec(-1, 0, 0)
V3.right = vec(1, 0, 0)
V3.forward = vec(0, 0, 1)
V3.back = vec(0, 0, -1)
function V3.Dot(a, b) return a.x * b.x + a.y * b.y + a.z * b.z end
function V3.Cross(a, b)
  return vec(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x)
end
function V3.Distance(a, b) return (a - b).magnitude end
function V3.Lerp(a, b, t)
  t = math.max(0, math.min(1, t))
  return vec(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, a.z + (b.z - a.z) * t)
end
function V3.LerpUnclamped(a, b, t)
  return vec(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, a.z + (b.z - a.z) * t)
end
function V3.MoveTowards(a, b, maxDelta)
  local d = b - a
  local m = d.magnitude
  if m <= maxDelta or m == 0 then
    return vec(b.x, b.y, b.z)
  end
  return a + d / m * maxDelta
end
function V3.Min(a, b) return vec(math.min(a.x, b.x), math.min(a.y, b.y), math.min(a.z, b.z)) end
function V3.Max(a, b) return vec(math.max(a.x, b.x), math.max(a.y, b.y), math.max(a.z, b.z)) end
function V3.Scale(a, b) return vec(a.x * b.x, a.y * b.y, a.z * b.z) end
function V3.ClampMagnitude(a, maxLength)
  local m = a.magnitude
  if m > maxLength and m > 1e-6 then
    return a / m * maxLength
  end
  return vec(a.x, a.y, a.z)
end
function V3.Angle(a, b)
  local la, lb = a.magnitude, b.magnitude
  if la < 1e-6 or lb < 1e-6 then
    return 0
  end
  local d = math.max(-1, math.min(1, V3.Dot(a, b) / (la * lb)))
  return math.deg(math.acos(d))
end
function V3.Project(a, b)
  local d = V3.Dot(b, b)
  if d < 1e-9 then
    return vec(0, 0, 0)
  end
  return b * (V3.Dot(a, b) / d)
end
function V3.Reflect(direction, normal)
  return direction - normal * (2 * V3.Dot(direction, normal))
end
function V3.Set(v, x, y, z)
  v.x, v.y, v.z = x or 0, y or 0, z or 0
  return v
end
function V3.Normalize(v)
  local n = v.normalized
  v.x, v.y, v.z = n.x, n.y, n.z
  return v
end

-- Vector2 -------------------------------------------------------------------

local V2 = {}
local v2mt = {}
local function vec2(x, y)
  return setmetatable({ x = x or 0, y = y or 0 }, v2mt)
end
v2mt.__index = function(v, k)
  if k == "magnitude" then
    return math.sqrt(v.x * v.x + v.y * v.y)
  elseif k == "sqrMagnitude" then
    return v.x * v.x + v.y * v.y
  elseif k == "normalized" then
    local m = math.sqrt(v.x * v.x + v.y * v.y)
    if m > 1e-6 then
      return vec2(v.x / m, v.y / m)
    end
    return vec2(0, 0)
  end
  return V2[k]
end
v2mt.__add = function(a, b) return vec2(a.x + b.x, a.y + b.y) end
v2mt.__sub = function(a, b) return vec2(a.x - b.x, a.y - b.y) end
v2mt.__mul = function(a, b)
  if type(b) == "number" then
    return vec2(a.x * b, a.y * b)
  elseif type(a) == "number" then
    return vec2(a * b.x, a * b.y)
  end
  return vec2(a.x * b.x, a.y * b.y)
end
v2mt.__div = function(a, b)
  if type(b) == "number" then
    return vec2(a.x / b, a.y / b)
  end
  return vec2(a.x / b.x, a.y / b.y)
end
v2mt.__unm = function(a) return vec2(-a.x, -a.y) end
v2mt.__eq = function(a, b) return a.x == b.x and a.y == b.y end
v2mt.__tostring = function(v) return "(" .. v.x .. ", " .. v.y .. ")" end
setmetatable(V2, { __call = function(_, x, y) return vec2(x, y) end })
Vector2 = V2
V2.zero = vec2(0, 0)
V2.one = vec2(1, 1)
V2.up = vec2(0, 1)
V2.down = vec2(0, -1)
V2.left = vec2(-1, 0)
V2.right = vec2(1, 0)
function V2.Dot(a, b) return a.x * b.x + a.y * b.y end
function V2.Distance(a, b) return (a - b).magnitude end
function V2.Lerp(a, b, t)
  t = math.max(0, math.min(1, t))
  return vec2(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
end

-- Quaternion ----------------------------------------------------------------

local Q = {}
local qmt = {}
local function quat(x, y, z, w)
  return setmetatable({ x = x or 0, y = y or 0, z = z or 0, w = w == nil and 1 or w }, qmt)
end
qmt.__index = Q
local function qmul(a, b)
  return quat(
    a.w * b.x + a.x * b.w + a.y * b.z - a.z * b.y,
    a.w * b.y - a.x * b.z + a.y * b.w + a.z * b.x,
    a.w * b.z + a.x * b.y - a.y * b.x + a.z * b.w,
    a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z
  )
end
local function qrotate(q, v)
  local ux, uy, uz = q.x, q.y, q.z
  local s = q.w
  local cx = uy * v.z - uz * v.y
  local cy = uz * v.x - ux * v.z
  local cz = ux * v.y - uy * v.x
  local c2x = uy * cz - uz * cy
  local c2y = uz * cx - ux * cz
  local c2z = ux * cy - uy * cx
  return vec(
    v.x + 2 * (s * cx + c2x),
    v.y + 2 * (s * cy + c2y),
    v.z + 2 * (s * cz + c2z)
  )
end
qmt.__mul = function(a, b)
  if b.w ~= nil then
    return qmul(a, b)
  end
  return qrotate(a, b)
end
qmt.__eq = function(a, b)
  return a.x == b.x and a.y == b.y and a.z == b.z and a.w == b.w
end
qmt.__tostring = function(q)
  return "(" .. q.x .. ", " .. q.y .. ", " .. q.z .. ", " .. q.w .. ")"
end
setmetatable(Q, {
  __call = function(_, x, y, z, w) return quat(x, y, z, w) end,
})
Quaternion = Q
Q.identity = quat(0, 0, 0, 1)
function Q.Euler(x, y, z)
  if type(x) == "table" then
    x, y, z = x.x or 0, x.y or 0, x.z or 0
  end
  local qx = quat(math.sin(math.rad(x or 0) / 2), 0, 0, math.cos(math.rad(x or 0) / 2))
  local qy = quat(0, math.sin(math.rad(y or 0) / 2), 0, math.cos(math.rad(y or 0) / 2))
  local qz = quat(0, 0, math.sin(math.rad(z or 0) / 2), math.cos(math.rad(z or 0) / 2))
  return qmul(qy, qmul(qx, qz))
end
function Q.AngleAxis(angle, axis)
  local n = axis.normalized
  local half = math.rad(angle) / 2
  local s = math.sin(half)
  return quat(n.x * s, n.y * s, n.z * s, math.cos(half))
end
function Q.Inverse(q)
  local n = q.x * q.x + q.y * q.y + q.z * q.z + q.w * q.w
  if n < 1e-12 then
    return quat(0, 0, 0, 1)
  end
  return quat(-q.x / n, -q.y / n, -q.z / n, q.w / n)
end
function Q.Normalize(q)
  local n = math.sqrt(q.x * q.x + q.y * q.y + q.z * q.z + q.w * q.w)
  if n < 1e-12 then
    return quat(0, 0, 0, 1)
  end
  return quat(q.x / n, q.y / n, q.z / n, q.w / n)
end
function Q.Slerp(a, b, t)
  t = math.max(0, math.min(1, t))
  local d = a.x * b.x + a.y * b.y + a.z * b.z + a.w * b.w
  local bx, by, bz, bw = b.x, b.y, b.z, b.w
  if d < 0 then
    d = -d
    bx, by, bz, bw = -bx, -by, -bz, -bw
  end
  if d > 0.9995 then
    return Q.Normalize(quat(
      a.x + (bx - a.x) * t,
      a.y + (by - a.y) * t,
      a.z + (bz - a.z) * t,
      a.w + (bw - a.w) * t
    ))
  end
  local theta = math.acos(d)
  local s = math.sin(theta)
  local wa = math.sin((1 - t) * theta) / s
  local wb = math.sin(t * theta) / s
  return quat(a.x * wa + bx * wb, a.y * wa + by * wb, a.z * wa + bz * wb, a.w * wa + bw * wb)
end
function Q.LookRotation(forward)
  if forward.magnitude < 1e-6 then
    return quat(0, 0, 0, 1)
  end
  forward = forward.normalized
  local up = Vector3.up
  if math.abs(V3.Dot(forward, up)) > 0.999 then
    up = Vector3.forward
  end
  local right = V3.Cross(up, forward).normalized
  local trueUp = V3.Cross(forward, right)
  local m00, m01, m02 = right.x, trueUp.x, forward.x
  local m10, m11, m12 = right.y, trueUp.y, forward.y
  local m20, m21, m22 = right.z, trueUp.z, forward.z
  local tr = m00 + m11 + m22
  local qx, qy, qz, qw
  if tr > 0 then
    local s = math.sqrt(tr + 1) * 2
    qw = 0.25 * s
    qx = (m21 - m12) / s
    qy = (m02 - m20) / s
    qz = (m10 - m01) / s
  elseif m00 > m11 and m00 > m22 then
    local s = math.sqrt(1 + m00 - m11 - m22) * 2
    qw = (m21 - m12) / s
    qx = 0.25 * s
    qy = (m01 + m10) / s
    qz = (m02 + m20) / s
  elseif m11 > m22 then
    local s = math.sqrt(1 + m11 - m00 - m22) * 2
    qw = (m02 - m20) / s
    qx = (m01 + m10) / s
    qy = 0.25 * s
    qz = (m12 + m21) / s
  else
    local s = math.sqrt(1 + m22 - m00 - m11) * 2
    qw = (m10 - m01) / s
    qx = (m02 + m20) / s
    qy = (m12 + m21) / s
    qz = 0.25 * s
  end
  return quat(qx, qy, qz, qw)
end

-- Mathf ---------------------------------------------------------------------

Mathf = {
  PI = math.pi,
  Infinity = math.huge,
  NegativeInfinity = -math.huge,
  Deg2Rad = math.rad(1),
  Rad2Deg = math.deg(1),
  Epsilon = 1e-6,
  Abs = math.abs,
  Min = math.min,
  Max = math.max,
  Sin = math.sin,
  Cos = math.cos,
  Tan = math.tan,
  Asin = math.asin,
  Acos = math.acos,
  Atan = math.atan,
  Atan2 = math.atan2,
  Sqrt = math.sqrt,
  Pow = math.pow,
  Exp = math.exp,
  Log = math.log,
  Log10 = math.log10,
  Floor = math.floor,
  Ceil = math.ceil,
  Sign = function(x) return x >= 0 and 1 or -1 end,
  Round = function(x)
    local f = math.floor(x)
    local d = x - f
    if d > 0.5 then
      return f + 1
    end
    if d < 0.5 then
      return f
    end
    if f % 2 == 0 then
      return f
    end
    return f + 1
  end,
}
function Mathf.Clamp(v, lo, hi)
  if v < lo then return lo elseif v > hi then return hi end
  return v
end
function Mathf.Clamp01(v) return Mathf.Clamp(v, 0, 1) end
function Mathf.Lerp(a, b, t) return a + (b - a) * Mathf.Clamp01(t) end
function Mathf.LerpUnclamped(a, b, t) return a + (b - a) * t end
function Mathf.InverseLerp(a, b, v)
  if a == b then return 0 end
  return Mathf.Clamp01((v - a) / (b - a))
end
function Mathf.MoveTowards(cur, target, maxDelta)
  if math.abs(target - cur) <= maxDelta then return target end
  return cur + Mathf.Sign(target - cur) * maxDelta
end
function Mathf.Repeat(t, length)
  return t - math.floor(t / length) * length
end
function Mathf.PingPong(t, length)
  t = Mathf.Repeat(t, length * 2)
  if t > length then return length * 2 - t end
  return t
end
function Mathf.Approximately(a, b)
  return math.abs(b - a) < math.max(1e-6 * math.max(math.abs(a), math.abs(b)), 1e-45 * 8)
end
function Mathf.SmoothStep(from, to, t)
  t = Mathf.Clamp01(t)
  return from + (to - from) * t * t * (3 - 2 * t)
end

-- Random (deterministic LCG per Lua state) ----------------------------------

local rng_state = 20261231
local function next_rand()
  rng_state = (rng_state * 1664525 + 1013904223) % 4294967296
  return rng_state / 4294967296
end
Random = {}
function Random.InitState(seed)
  rng_state = math.floor(seed) % 4294967296
end
function Random.value()
  return next_rand()
end
function Random.Range(min, max)
  if math.type(min) == "integer" and math.type(max) == "integer" then
    return min + math.floor(next_rand() * (max - min))
  end
  return min + (max - min) * next_rand()
end
function Random.insideUnitCircle()
  local angle = next_rand() * math.pi * 2
  local r = math.sqrt(next_rand())
  return Vector2(math.cos(angle) * r, math.sin(angle) * r)
end
function Random.onUnitSphere()
  local z = next_rand() * 2 - 1
  local angle = next_rand() * math.pi * 2
  local r = math.sqrt(math.max(0, 1 - z * z))
  return Vector3(math.cos(angle) * r, math.sin(angle) * r, z)
end
function Random.insideUnitSphere()
  return Random.onUnitSphere() * (next_rand() ^ (1 / 3))
end

-- Color ---------------------------------------------------------------------

local C = {}
local cmt = {}
local function color(r, g, b, a)
  return setmetatable({ r = r or 0, g = g or 0, b = b or 0, a = a == nil and 1 or a }, cmt)
end
cmt.__index = C
cmt.__eq = function(x, y)
  return x.r == y.r and x.g == y.g and x.b == y.b and x.a == y.a
end
cmt.__tostring = function(c)
  return "RGBA(" .. c.r .. ", " .. c.g .. ", " .. c.b .. ", " .. c.a .. ")"
end
setmetatable(C, { __call = function(_, r, g, b, a) return color(r, g, b, a) end })
Color = C
C.white = color(1, 1, 1, 1)
C.black = color(0, 0, 0, 1)
C.red = color(1, 0, 0, 1)
C.green = color(0, 1, 0, 1)
C.blue = color(0, 0, 1, 1)
C.yellow = color(1, 0.92, 0.016, 1)
C.cyan = color(0, 1, 1, 1)
C.magenta = color(1, 0, 1, 1)
C.gray = color(0.5, 0.5, 0.5, 1)
C.grey = C.gray
C.clear = color(0, 0, 0, 0)
function C.Lerp(a, b, t)
  t = math.max(0, math.min(1, t))
  return color(
    a.r + (b.r - a.r) * t,
    a.g + (b.g - a.g) * t,
    a.b + (b.b - a.b) * t,
    a.a + (b.a - a.a) * t
  )
end
function C.LerpUnclamped(a, b, t)
  return color(
    a.r + (b.r - a.r) * t,
    a.g + (b.g - a.g) * t,
    a.b + (b.b - a.b) * t,
    a.a + (b.a - a.a) * t
  )
end

-- Time ----------------------------------------------------------------------

Time = setmetatable({}, {
  __index = function(_, key)
    if key == "deltaTime" then return F.delta_time()
    elseif key == "time" then return F.time()
    elseif key == "fixedDeltaTime" then return F.fixed_delta_time()
    elseif key == "fixedTime" then return F.fixed_time()
    elseif key == "unscaledDeltaTime" then return F.unscaled_delta_time()
    elseif key == "unscaledTime" then return F.unscaled_time()
    elseif key == "timeScale" then return F.time_scale()
    elseif key == "frameCount" then return F.frame_count()
    elseif key == "realtimeSinceStartup" then return F.realtime_since_startup()
    elseif key == "maximumDeltaTime" then return F.get_maximum_delta_time()
    end
    return nil
  end,
  __newindex = function(_, key, value)
    if key == "timeScale" then
      F.set_time_scale(value)
    elseif key == "maximumDeltaTime" then
      F.set_maximum_delta_time(value)
    else
      error("Time." .. tostring(key) .. " is read-only")
    end
  end,
})

-- Input and KeyCode ---------------------------------------------------------

KeyCode = {}
for i = 0, 25 do
  KeyCode[string.char(65 + i)] = 97 + i
end
for i = 0, 9 do
  KeyCode["Alpha" .. i] = 48 + i
end
KeyCode.Space = 32
KeyCode.Return = 13
KeyCode.Escape = 27
KeyCode.Tab = 9
KeyCode.Backspace = 8
KeyCode.Delete = 127
KeyCode.UpArrow = 273
KeyCode.DownArrow = 274
KeyCode.RightArrow = 275
KeyCode.LeftArrow = 276
KeyCode.LeftShift = 304
KeyCode.RightShift = 303
KeyCode.LeftControl = 306
KeyCode.RightControl = 305
KeyCode.LeftAlt = 308
KeyCode.RightAlt = 307
for i = 1, 12 do
  KeyCode["F" .. i] = 281 + i
end

Input = setmetatable({}, {
  __index = function(_, key)
    if key == "mousePosition" then
      local x, y = F.mouse_position()
      return vec(x, y, 0)
    end
    return nil
  end,
})
function Input.GetKey(key) return F.get_key(key) end
function Input.GetKeyDown(key) return F.get_key_down(key) end
function Input.GetKeyUp(key) return F.get_key_up(key) end
function Input.GetAxis(name) return F.get_axis(name) end
function Input.GetAxisRaw(name) return F.get_axis_raw(name) end
function Input.GetMouseButton(button) return F.mouse_button(button or 0) end
function Input.GetMouseButtonDown(button) return F.mouse_button_down(button or 0) end
function Input.GetMouseButtonUp(button) return F.mouse_button_up(button or 0) end
function Input.anyKey() return F.any_key() end
function Input.anyKeyDown() return F.any_key_down() end

local wrap_audiosource
local wrap_gameobject

local transform_mt = {}
local function wrap_transform(h)
  return setmetatable({ _h = h }, transform_mt)
end
transform_mt.__index = function(self, key)
  local h = self._h
  if key == "gameObject" then
    return wrap_gameobject(h)
  elseif key == "transform" then
    return self
  elseif key == "name" then
    return F.get_name(h)
  elseif key == "position" then
    return vec(F.get_position(h))
  elseif key == "localPosition" then
    return vec(F.get_local_position(h))
  elseif key == "rotation" or key == "eulerAngles" then
    return vec(F.get_rotation(h))
  elseif key == "localRotation" or key == "localEulerAngles" then
    return vec(F.get_local_rotation(h))
  elseif key == "localScale" or key == "scale" then
    return vec(F.get_scale(h))
  elseif key == "lossyScale" then
    return vec(F.get_lossy_scale(h))
  elseif key == "name" then
    return F.get_name(h)
  elseif key == "forward" then
    return vec(F.get_forward(h))
  elseif key == "right" then
    return vec(F.get_right(h))
  elseif key == "up" then
    return vec(F.get_up(h))
  elseif key == "parent" then
    local p = F.get_parent(h)
    if p == nil then
      return nil
    end
    return wrap_transform(p)
  elseif key == "root" then
    return wrap_transform(F.get_root(h))
  elseif key == "childCount" then
    return F.get_child_count(h)
  elseif key == "GetChild" then
    return function(self, i)
      local c = F.get_child(self._h, i)
      if c == nil then
        return nil
      end
      return wrap_transform(c)
    end
  elseif key == "Find" then
    return function(self, name)
      local c = F.find_child(self._h, name)
      if c == nil then
        return nil
      end
      return wrap_transform(c)
    end
  elseif key == "Translate" then
    return function(self, x, y, z)
      if type(x) == "table" then
        F.translate(self._h, x.x or 0, x.y or 0, x.z or 0)
      else
        F.translate(self._h, x or 0, y or 0, z or 0)
      end
    end
  elseif key == "Rotate" then
    return function(self, x, y, z)
      if type(x) == "table" then
        F.rotate(self._h, x.x or 0, x.y or 0, x.z or 0)
      else
        F.rotate(self._h, x or 0, y or 0, z or 0)
      end
    end
  elseif key == "TransformPoint" then
    return function(self, v) return vec(F.transform_point(self._h, v.x or 0, v.y or 0, v.z or 0)) end
  elseif key == "InverseTransformPoint" then
    return function(self, v) return vec(F.inverse_transform_point(self._h, v.x or 0, v.y or 0, v.z or 0)) end
  elseif key == "TransformDirection" then
    return function(self, v) return vec(F.transform_direction(self._h, v.x or 0, v.y or 0, v.z or 0)) end
  elseif key == "InverseTransformDirection" then
    return function(self, v) return vec(F.inverse_transform_direction(self._h, v.x or 0, v.y or 0, v.z or 0)) end
  elseif key == "IsChildOf" then
    return function(self, parent)
      if parent == nil then return false end
      return F.is_child_of(self._h, parent._h or parent)
    end
  elseif key == "DetachChildren" then
    return function(self) F.detach_children(self._h) end
  end
  return nil
end
transform_mt.__eq = function(a, b)
  return a._h == b._h
end
transform_mt.__newindex = function(self, key, value)
  local h = self._h
  if key == "name" then
    F.set_name(h, tostring(value))
  elseif key == "position" then
    F.set_position(h, value.x or 0, value.y or 0, value.z or 0)
  elseif key == "localPosition" then
    F.set_local_position(h, value.x or 0, value.y or 0, value.z or 0)
  elseif key == "rotation" or key == "eulerAngles" then
    F.set_rotation(h, value.x or 0, value.y or 0, value.z or 0)
  elseif key == "localRotation" or key == "localEulerAngles" then
    F.set_local_rotation(h, value.x or 0, value.y or 0, value.z or 0)
  elseif key == "localScale" or key == "scale" then
    F.set_scale(h, value.x or 1, value.y or 1, value.z or 1)
  elseif key == "parent" then
    if value == nil then
      F.set_parent(h, nil, true)
    else
      F.set_parent(h, value._h or value, true)
    end
  else
    rawset(self, key, value)
  end
end

local function component_get(h, key)
  if key == "gameObject" then
    return wrap_gameobject(h)
  elseif key == "transform" then
    return wrap_transform(h)
  elseif key == "name" then
    return F.get_name(h)
  end
  return nil
end

local function component_set(h, key, value)
  if key == "name" then
    F.set_name(h, tostring(value))
    return true
  end
  return false
end

local audiosource_mt = {}
audiosource_mt.__index = function(self, key)
  local common = component_get(self._h, key)
  if common ~= nil then
    return common
  end
  if key == "Play" then
    return function(self) F.audio_play(self._h) end
  elseif key == "Stop" then
    return function(self) F.audio_stop(self._h) end
  end
  return nil
end
audiosource_mt.__newindex = function(self, key, value)
  if not component_set(self._h, key, value) then
    rawset(self, key, value)
  end
end
wrap_audiosource = function(h)
  return setmetatable({ _h = h }, audiosource_mt)
end

local camera_mt = {}
camera_mt.__index = function(self, key)
  local common = component_get(self._h, key)
  if common ~= nil then
    return common
  end
  local h = self._h
  if key == "fieldOfView" then
    return F.get_camera_fov(h)
  elseif key == "orthographic" then
    return F.get_camera_orthographic(h)
  end
  return nil
end
camera_mt.__newindex = function(self, key, value)
  if component_set(self._h, key, value) then
    return
  end
  local h = self._h
  if key == "fieldOfView" then
    F.set_camera_fov(h, value)
  elseif key == "orthographic" then
    F.set_camera_orthographic(h, value)
  else
    rawset(self, key, value)
  end
end
local function wrap_camera(h)
  return setmetatable({ _h = h }, camera_mt)
end

local light_mt = {}
light_mt.__index = function(self, key)
  local common = component_get(self._h, key)
  if common ~= nil then
    return common
  end
  local h = self._h
  if key == "color" then
    return vec(F.get_light_color(h))
  elseif key == "intensity" then
    return F.get_light_intensity(h)
  end
  return nil
end
light_mt.__newindex = function(self, key, value)
  if component_set(self._h, key, value) then
    return
  end
  local h = self._h
  if key == "color" then
    F.set_light_color(h, value.x or 1, value.y or 1, value.z or 1)
  elseif key == "intensity" then
    F.set_light_intensity(h, value)
  else
    rawset(self, key, value)
  end
end
local function wrap_light(h)
  return setmetatable({ _h = h }, light_mt)
end

local rigidbody_mt = {}
rigidbody_mt.__index = function(self, key)
  local common = component_get(self._h, key)
  if common ~= nil then
    return common
  end
  local h = self._h
  if key == "velocity" then
    return vec(F.get_velocity(h))
  elseif key == "AddForce" then
    return function(self, force)
      F.add_force(self._h, force.x or 0, force.y or 0, force.z or 0)
    end
  end
  return nil
end
rigidbody_mt.__newindex = function(self, key, value)
  if component_set(self._h, key, value) then
    return
  end
  local h = self._h
  if key == "velocity" then
    F.set_velocity(self._h, value.x or 0, value.y or 0, value.z or 0)
  else
    rawset(self, key, value)
  end
end
local function wrap_rigidbody(h)
  return setmetatable({ _h = h }, rigidbody_mt)
end

local meshrenderer_mt = {}
meshrenderer_mt.__index = function(self, key)
  local common = component_get(self._h, key)
  if common ~= nil then
    return common
  end
  local h = self._h
  if key == "mesh" then
    return F.get_mesh(h)
  elseif key == "color" then
    return vec(F.get_material_color(h))
  elseif key == "metallic" then
    return F.get_material_metallic(h)
  elseif key == "roughness" then
    return F.get_material_roughness(h)
  elseif key == "texture" then
    return F.get_material_texture(h)
  elseif key == "shader" then
    return F.get_material_shader(h)
  end
  return nil
end
meshrenderer_mt.__newindex = function(self, key, value)
  if component_set(self._h, key, value) then
    return
  end
  local h = self._h
  if key == "mesh" then
    F.set_mesh(h, tostring(value))
  elseif key == "color" then
    F.set_material_color(h, value.x or 1, value.y or 1, value.z or 1)
  elseif key == "metallic" then
    F.set_material_metallic(h, value)
  elseif key == "roughness" then
    F.set_material_roughness(h, value)
  elseif key == "texture" then
    F.set_material_texture(h, value)
  elseif key == "shader" then
    F.set_material_shader(h, tostring(value))
  else
    rawset(self, key, value)
  end
end
local function wrap_meshrenderer(h)
  return setmetatable({ _h = h }, meshrenderer_mt)
end

local spriterenderer_mt = {}
spriterenderer_mt.__index = function(self, key)
  local common = component_get(self._h, key)
  if common ~= nil then
    return common
  end
  if key == "texture" then
    return self._texture
  elseif key == "color" then
    return self._color or vec(1, 1, 1)
  end
  return nil
end
spriterenderer_mt.__newindex = function(self, key, value)
  if component_set(self._h, key, value) then
    return
  end
  local h = self._h
  if key == "texture" then
    self._texture = value
    F.set_sprite_texture(h, value)
  elseif key == "color" then
    self._color = value
    F.set_sprite_color(h, value.x or 1, value.y or 1, value.z or 1)
  elseif key == "size" then
    F.set_sprite_size(h, value.x or 1, value.y or 1)
  else
    rawset(self, key, value)
  end
end
local function wrap_spriterenderer(h)
  return setmetatable({ _h = h }, spriterenderer_mt)
end

local gameobject_mt = {}
gameobject_mt.__index = function(self, key)
  local h = self._h
  if key == "transform" then
    return wrap_transform(h)
  elseif key == "name" then
    return F.get_name(h)
  elseif key == "layer" then
    return F.get_layer(h)
  elseif key == "activeSelf" then
    return F.get_active_self(h)
  elseif key == "activeInHierarchy" then
    return F.get_active_in_hierarchy(h)
  elseif key == "SetActive" then
    return function(self, active) F.set_active(self._h, not not active) end
  elseif key == "SetScript" then
    return function(self, path) return F.set_script(self._h, path) end
  elseif key == "AddComponent" then
    return function(self, name) return F.add_component(self._h, name) end
  elseif key == "RemoveComponent" then
    return function(self, name) return F.remove_component(self._h, name) end
  elseif key == "HasComponent" then
    return function(self, name) return F.has_component(self._h, name) end
  elseif key == "GetComponent" then
    return function(self, name)
      if name == "AudioSource" then
        if not F.has_component(self._h, name) then
          return nil
        end
        return wrap_audiosource(self._h)
      elseif name == "MeshRenderer" then
        if not F.has_component(self._h, name) then
          return nil
        end
        return wrap_meshrenderer(self._h)
      elseif name == "SpriteRenderer" then
        if not F.has_component(self._h, name) then
          return nil
        end
        return wrap_spriterenderer(self._h)
      elseif name == "Rigidbody" then
        if not F.has_component(self._h, name) then
          return nil
        end
        return wrap_rigidbody(self._h)
      elseif name == "Camera" then
        if not F.has_component(self._h, name) then
          return nil
        end
        return wrap_camera(self._h)
      elseif name == "Light" then
        if not F.has_component(self._h, name) then
          return nil
        end
        return wrap_light(self._h)
      end
      return nil
    end
  end
  return nil
end
gameobject_mt.__newindex = function(self, key, value)
  if key == "name" then
    F.set_name(self._h, tostring(value))
  elseif key == "layer" then
    F.set_layer(self._h, value)
  else
    rawset(self, key, value)
  end
end
gameobject_mt.__eq = function(a, b)
  return a._h == b._h
end
wrap_gameobject = function(h)
  return setmetatable({ _h = h }, gameobject_mt)
end

Camera = setmetatable({}, {
  __index = function(_, key)
    if key == "main" then
      local h = F.find_camera()
      if h == nil then
        return nil
      end
      return wrap_camera(h)
    end
    return nil
  end,
})

GameObject = {}
function GameObject.Find(name)
  local h = F.find(name)
  if h == nil then
    return nil
  end
  return wrap_gameobject(h)
end
function GameObject.CreatePrimitive(kind, parent)
  local h = F.create_primitive(kind, parent and (parent._h or parent) or nil)
  return wrap_gameobject(h)
end
function GameObject.Create(name, parent)
  local h = F.create_gameobject(name, parent and (parent._h or parent) or nil)
  return wrap_gameobject(h)
end

Debug = {
  Log = function(msg) F.log(tostring(msg)) end,
  LogWarning = function(msg) F.log(tostring(msg)) end,
  LogError = function(msg) F.log(tostring(msg)) end,
  Assert = function(condition, message)
    if not condition then
      F.log("[assert] " .. tostring(message or "assertion failed"))
    end
  end,
}

function __fabr_bind(h)
  gameObject = wrap_gameobject(h)
  transform = wrap_transform(h)
end

function __fabr_wrap(h)
  return wrap_gameobject(h)
end

Physics = setmetatable({}, {
  __index = function(_, key)
    if key == "gravity" then
      return vec(F.get_gravity())
    end
    return nil
  end,
  __newindex = function(t, key, value)
    if key == "gravity" then
      F.set_gravity(value.x or 0, value.y or -9.81, value.z or 0)
    else
      rawset(t, key, value)
    end
  end,
})
local function wrap_hit(h, point, normal, distance)
  return { object = wrap_gameobject(h), point = point, normal = normal, distance = distance }
end
function Physics.Raycast(origin, direction, maxDistance, layerMask)
  local h = F.raycast(origin.x, origin.y, origin.z, direction.x, direction.y, direction.z, maxDistance or 1000, layerMask)
  if h == nil then
    return nil
  end
  return wrap_gameobject(h)
end
function Physics.RaycastHit(origin, direction, maxDistance, layerMask)
  local h = F.raycast(origin.x, origin.y, origin.z, direction.x, direction.y, direction.z, maxDistance or 1000, layerMask)
  if h == nil then
    return nil
  end
  return wrap_hit(h, vec(F.last_hit_point()), vec(F.last_hit_normal()), F.last_hit_distance())
end
function Physics.RaycastAll(origin, direction, maxDistance, layerMask)
  local count = F.raycast_all_count(origin.x, origin.y, origin.z, direction.x, direction.y, direction.z, maxDistance or 1000, layerMask)
  local hits = {}
  for i = 0, count - 1 do
    local h = F.raycast_all_get(i)
    hits[#hits + 1] = wrap_hit(h, vec(F.query_hit_point(i)), vec(F.query_hit_normal(i)), F.query_hit_distance(i))
  end
  return hits
end
function Physics.OverlapSphere(center, radius, layerMask)
  local count = F.overlap_sphere_count(center.x, center.y, center.z, radius, layerMask)
  local list = {}
  for i = 0, count - 1 do
    local h = F.overlap_sphere_get(i)
    list[#list + 1] = wrap_gameobject(h)
  end
  return list
end

SceneManager = {}
function SceneManager.LoadScene(path)
  return F.load_scene(path, false)
end
function SceneManager.LoadSceneAdditive(path)
  return F.load_scene(path, true)
end

Object = {}
function Object.DontDestroyOnLoad(target)
  F.dont_destroy_on_load(target._h or target)
end
function Object.Instantiate(target, position, rotation)
  local handle = target._h or target
  local h = F.instantiate(handle)
  if h == nil then
    return nil
  end
  local go = wrap_gameobject(h)
  if position then
    go.transform.position = position
  end
  if rotation then
    go.transform.rotation = rotation
  end
  return go
end
function Object.InstantiatePrefab(path, position, rotation)
  local h = F.instantiate_prefab(path, position, rotation)
  if h == nil then
    return nil
  end
  return wrap_gameobject(h)
end
function Object.Destroy(target)
  F.destroy(target._h or target)
end
Instantiate = Object.Instantiate
Destroy = Object.Destroy

-- Coroutines ----------------------------------------------------------------

local coroutines = {}
local next_coroutine_id = 1
local current_frame = -1
local current_fixed = -1

function __fabr_step_begin(mode, id)
  if mode == "frame" then
    current_frame = id
  else
    current_fixed = id
  end
end

function WaitForSeconds(seconds)
  return { _fabr_kind = "seconds", _fabr_wait = seconds or 0 }
end
function WaitForFixedUpdate()
  return { _fabr_kind = "fixed", _fabr_wait = 0 }
end
function WaitForEndOfFrame()
  return { _fabr_kind = "frame", _fabr_wait = 0 }
end

local function resume_coroutine(entry, ...)
  if entry.dead then
    return
  end
  local ok, result = coroutine.resume(entry.co, ...)
  if not ok then
    F.log("[coroutine error] " .. tostring(result))
    entry.dead = true
    coroutines[entry.handle] = nil
    return
  end
  if coroutine.status(entry.co) == "dead" then
    entry.dead = true
    coroutines[entry.handle] = nil
    return
  end
  if type(result) == "table" and result._fabr_kind then
    entry.kind = result._fabr_kind
    entry.wait = result._fabr_wait or 0
  else
    entry.kind = "frame"
    entry.wait = 0
  end
  if entry.kind == "fixed" then
    entry.eligible_fixed = current_fixed + 1
  else
    entry.eligible_frame = current_frame + 1
  end
end

function StartCoroutine(fn, ...)
  local co
  if type(fn) == "thread" then
    co = fn
  elseif type(fn) == "function" then
    co = coroutine.create(fn)
  else
    error("StartCoroutine expects a function or coroutine, got " .. type(fn))
  end
  local id = next_coroutine_id
  next_coroutine_id = next_coroutine_id + 1
  local entry = {
    co = co,
    wait = 0,
    kind = "frame",
    dead = false,
    handle = id,
    eligible_frame = current_frame + 1,
    eligible_fixed = current_fixed + 1,
  }
  coroutines[id] = entry
  resume_coroutine(entry, ...)
  return id
end

function StopCoroutine(id)
  local entry = coroutines[id]
  if entry then
    entry.dead = true
    coroutines[id] = nil
  end
end

function StopAllCoroutines()
  for _, entry in pairs(coroutines) do
    entry.dead = true
  end
  coroutines = {}
end

function __fabr_tick_coroutines(dt, mode)
  local ids = {}
  for id in pairs(coroutines) do
    ids[#ids + 1] = id
  end
  table.sort(ids)
  for _, id in ipairs(ids) do
    local entry = coroutines[id]
    if entry and not entry.dead then
      if entry.kind == "fixed" then
        if mode == "fixed" and current_fixed >= (entry.eligible_fixed or 0) then
          resume_coroutine(entry)
        end
      elseif mode == "frame" and current_frame >= (entry.eligible_frame or 0) then
        if entry.kind == "seconds" then
          entry.wait = entry.wait - dt
          if entry.wait <= 0 then
            resume_coroutine(entry)
          end
        else
          resume_coroutine(entry)
        end
      end
    end
  end
end
