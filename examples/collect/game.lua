local pickups = {}
local score = 0
local total = 0
local won = false
local audio

local spots = {
  { -4, -3 }, { 4, -3 }, { -4, 3 }, { 4, 3 },
  { 0, -5 }, { 0, 5 }, { -6, 0 }, { 6, 0 },
}

local function spawn_pickups()
  for i, spot in ipairs(spots) do
    local orb = GameObject.CreatePrimitive("Sphere")
    orb.name = "Orb" .. i
    orb.transform.position = Vector3(spot[1], 0.7, spot[2])
    orb.transform.localScale = Vector3(0.8, 0.8, 0.8)
    local renderer = orb:GetComponent("MeshRenderer")
    renderer.color = Vector3(0.2, 0.85, 0.55)
    renderer.metallic = 0.6
    renderer.roughness = 0.25
    pickups[#pickups + 1] = orb
  end
  total = #pickups
end

local function reset_game()
  for i = 1, #pickups do
    Object.Destroy(pickups[i])
  end
  pickups = {}
  score = 0
  won = false
  spawn_pickups()
  local player = GameObject.Find("Player")
  if player then
    player.transform.position = Vector3(0, 0.5, 0)
  end
  Debug.Log("collect: new game - " .. total .. " orbs")
end

function Awake()
  audio = gameObject:GetComponent("AudioSource")
end

function Start()
  spawn_pickups()
  Debug.Log("collect: pick up " .. total .. " orbs with WASD or arrows")
end

function Update()
  local player = GameObject.Find("Player")
  if not player then
    return
  end
  local player_pos = player.transform.position
  for i = #pickups, 1, -1 do
    local orb = pickups[i]
    local p = orb.transform.position
    orb.transform:Rotate(0, 120 * Time.deltaTime, 0)
    orb.transform.position = Vector3(p.x, 0.7 + math.sin(Time.time * 2.0 + i) * 0.15, p.z)
    if Vector3.Distance(player_pos, orb.transform.position) < 1.4 then
      if audio then
        audio:Play()
      end
      Object.Destroy(orb)
      table.remove(pickups, i)
      score = score + 1
      local renderer = player:GetComponent("MeshRenderer")
      renderer.color = Vector3(0.25 + 0.07 * score, 0.6, 0.95 - 0.06 * score)
      Debug.Log("collect: score " .. score .. "/" .. total)
      if score >= total and not won then
        won = true
        Debug.Log("collect: you win! Press R to play again")
      end
    end
  end
  if won and Input.GetKeyDown(KeyCode.R) then
    reset_game()
  end
end
