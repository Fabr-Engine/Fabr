local renderer
local t = 0

function Awake()
  renderer = gameObject:GetComponent("MeshRenderer")
end

function Start()
  Debug.Log("lua_material: start on " .. gameObject.name)
  renderer.color = Vector3(0.9, 0.35, 0.2)
  renderer.metallic = 0.4
  renderer.roughness = 0.3
end

function Update()
  t = t + Time.deltaTime
  transform.position = Vector3(0, math.sin(t * 2) * 0.4 + 0.5, 0)
  transform.rotation = Vector3(0, t * 60, 0)
  local pulse = 0.5 + 0.5 * math.sin(t * 3)
  renderer.color = Vector3(0.4 + 0.5 * pulse, 0.35, 0.2 + 0.5 * (1 - pulse))
end
