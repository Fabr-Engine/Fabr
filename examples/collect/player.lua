local speed = 6
local limit = 8

function Start()
  Debug.Log("collect: player ready (WASD or arrows to move)")
end

function Update()
  local h = Input.GetAxis("Horizontal")
  local v = Input.GetAxis("Vertical")
  local pos = transform.position
  local next_x = math.max(-limit, math.min(limit, pos.x + h * speed * Time.deltaTime))
  local next_z = math.max(-limit, math.min(limit, pos.z + v * speed * Time.deltaTime))
  transform.position = Vector3(next_x, 0.5, next_z)
  if h ~= 0 or v ~= 0 then
    local renderer = gameObject:GetComponent("MeshRenderer")
    renderer.color = Vector3(0.95, 0.75, 0.25)
  end
end
