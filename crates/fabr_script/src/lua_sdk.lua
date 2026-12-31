local F = _fabr

local function vec(x, y, z)
  return { x = x or 0, y = y or 0, z = z or 0 }
end
Vector3 = vec

local wrap_audiosource
local wrap_gameobject

local transform_mt = {}
local function wrap_transform(h)
  return setmetatable({ _h = h }, transform_mt)
end
transform_mt.__index = function(self, key)
  local h = self._h
  if key == "position" then
    return vec(F.get_position(h))
  elseif key == "localPosition" then
    return vec(F.get_local_position(h))
  elseif key == "rotation" or key == "eulerAngles" then
    return vec(F.get_rotation(h))
  elseif key == "localRotation" or key == "localEulerAngles" then
    return vec(F.get_local_rotation(h))
  elseif key == "localScale" or key == "scale" then
    return vec(F.get_scale(h))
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
    return wrap_gameobject(p)
  elseif key == "root" then
    return wrap_gameobject(F.get_root(h))
  elseif key == "childCount" then
    return F.get_child_count(h)
  elseif key == "GetChild" then
    return function(self, i)
      local c = F.get_child(self._h, i)
      if c == nil then
        return nil
      end
      return wrap_gameobject(c)
    end
  elseif key == "Find" then
    return function(self, name)
      local c = F.find_child(self._h, name)
      if c == nil then
        return nil
      end
      return wrap_gameobject(c)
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
  end
  return nil
end
transform_mt.__newindex = function(self, key, value)
  local h = self._h
  if key == "position" then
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

local gameobject_mt = {}
gameobject_mt.__index = function(self, key)
  local h = self._h
  if key == "transform" then
    return wrap_transform(h)
  elseif key == "name" then
    return F.get_name(h)
  elseif key == "activeSelf" then
    return F.get_active_self(h)
  elseif key == "activeInHierarchy" then
    return F.get_active_in_hierarchy(h)
  elseif key == "SetActive" then
    return function(self, active) F.set_active(self._h, not not active) end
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
gameobject_mt.__eq = function(a, b)
  return a._h == b._h
end
wrap_gameobject = function(h)
  return setmetatable({ _h = h }, gameobject_mt)
end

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
