local F = _fabr

local function vec(x, y, z)
  return { x = x or 0, y = y or 0, z = z or 0 }
end
Vector3 = vec

local transform_mt = {}
local function wrap_transform(h)
  return setmetatable({ _h = h }, transform_mt)
end
transform_mt.__index = function(self, key)
  local h = self._h
  if key == "position" or key == "localPosition" then
    local x, y, z = F.get_position(h)
    return vec(x, y, z)
  elseif key == "rotation" or key == "localRotation" or key == "eulerAngles" then
    local x, y, z = F.get_rotation(h)
    return vec(x, y, z)
  elseif key == "localScale" or key == "scale" then
    local x, y, z = F.get_scale(h)
    return vec(x, y, z)
  elseif key == "Translate" then
    return function(self, x, y, z) F.translate(self._h, x or 0, y or 0, z or 0) end
  elseif key == "Rotate" then
    return function(self, x, y, z) F.rotate(self._h, x or 0, y or 0, z or 0) end
  end
  return nil
end
transform_mt.__newindex = function(self, key, value)
  local h = self._h
  if key == "position" or key == "localPosition" then
    F.set_position(h, value.x or 0, value.y or 0, value.z or 0)
  elseif key == "rotation" or key == "localRotation" or key == "eulerAngles" then
    F.set_rotation(h, value.x or 0, value.y or 0, value.z or 0)
  elseif key == "localScale" or key == "scale" then
    F.set_scale(h, value.x or 1, value.y or 1, value.z or 1)
  else
    rawset(self, key, value)
  end
end

local wrap_audiosource

local gameobject_mt = {}
gameobject_mt.__index = function(self, key)
  local h = self._h
  if key == "transform" then
    return wrap_transform(h)
  elseif key == "name" then
    return F.get_name(h)
  elseif key == "GetComponent" then
    return function(self, name)
      if name == "AudioSource" then
        return wrap_audiosource(self._h)
      end
      return nil
    end
  end
  return nil
end
gameobject_mt.__newindex = function(self, key, value)
  if key == "name" then
    F.set_name(self._h, tostring(value))
  else
    rawset(self, key, value)
  end
end

local function wrap_gameobject(h)
  return setmetatable({ _h = h }, gameobject_mt)
end

local audiosource_mt = {}
audiosource_mt.__index = function(self, key)
  if key == "Play" then
    return function(self) F.audio_play(self._h) end
  elseif key == "Stop" then
    return function(self) F.audio_stop(self._h) end
  end
  return nil
end
wrap_audiosource = function(h)
  return setmetatable({ _h = h }, audiosource_mt)
end

GameObject = {}
function GameObject.Find(name)
  local h = F.find(name)
  if h == nil then
    return nil
  end
  return wrap_gameobject(h)
end

Time = { deltaTime = 0, time = 0 }
Debug = {
  Log = function(msg) F.log(tostring(msg)) end,
  LogWarning = function(msg) F.log(tostring(msg)) end,
  LogError = function(msg) F.log(tostring(msg)) end,
}

function __fabr_bind(h)
  gameObject = wrap_gameobject(h)
  transform = wrap_transform(h)
end

function __fabr_wrap(h)
  return wrap_gameobject(h)
end

Physics = {}
function Physics.Raycast(origin, direction, maxDistance)
  local h = F.raycast(origin.x, origin.y, origin.z, direction.x, direction.y, direction.z, maxDistance or 1000)
  if h == nil then
    return nil
  end
  return wrap_gameobject(h)
end

Object = {}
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
function Object.Destroy(target)
  F.destroy(target._h or target)
end
Instantiate = Object.Instantiate
Destroy = Object.Destroy
