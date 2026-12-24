# Transient zones

A transient zone is a small fastfile that holds one weapon model. The game loads the zone when a player has the weapon, and frees it when no player needs it. A mod with many weapons then uses much less memory.

The GUI supports transient zones for H1 multiplayer.

## Build the zones

1. Put the weapons in a mod CSV in `zone_source`, for example `mod.csv`. Put the weapon, model, surface, material and image files in `zonetool`, the same as for a usual build.
2. Open the H1 tab.
3. Right-click the CSV and select `Build transient zones`. You can also select `Tools > Build transient zones` and type the CSV name.
4. Read the list. It shows which models of each weapon become transient.
5. Select `Build`.
6. Copy all the files that the log names to your mod folder. Always ship them together.

Do not edit the CSV or the weapon files for this. The tool works on copies in `dump/transient_zones/<zone>`. It writes the finished zones to the `zone` folder of the game, and it replaces zones of the same name there.

To go back to a usual build, select `1. Build Zone`.

### What the list tells you

| Text | Meaning |
|---|---|
| View and world model | Both models become transient |
| View model only, World model only | The other model stays in the main zone. The log gives the reason |
| Model not in this mod | The CSV uses a model that is not in `zonetool`, for example a stock model |
| Model has another use | A different weapon field also uses the model, for example as a projectile. It must stay loaded |
| No surface file | The model is there, but an `xsurface` file is missing |
| No weapon file | The weapon JSON is missing. `Build` stays off until you add it |

## What the tool does

1. It reads the stock list `transient/patch_common_mp.asslist` from `patch_common_mp`.
2. It builds one zone for each view model (`mp_vm_<weapon>_tr`) and each world model (`mp_wm_<weapon>_tr`).
3. It measures each zone and adds it to a copy of the stock list.
4. It builds the main zone. The main zone holds references to the models, all their materials and images, the weapons with `hasTransientModels` set to `true`, and the new list as `override/transient/patch_common_mp.asslist`.
5. It runs `verifyzone` on each zone.

## Limits

- The client must load `override/` rawfiles and accept the 1.15 zone list. The `1.04-latest` branch of h1-mod does both. The unchanged 1.4 game accepts only 2048 zones, and the 1.15 list has more.
- The game reads the list when it sets up a level. The main zone must be loaded before that. `mod.ff` is.
- Only one list can win. Put all the transient weapons of a mod in one CSV.
- Attachment models stay in the main zone.
- A view model zone can be 10.1 MB at most, and a world model zone 8.8 MB. The build stops with a message if a model is too large.
- There is room for about 490 more zones.

## How the game uses the zones

The facts below come from the H1 multiplayer 1.15 executable. Addresses are RVAs. The slot counts are also checked in the 1.4 executable.

### Slots

`CL_TransientMem_AllocatePools` (0x74300) reserves a fixed number of slots for each pool:

| Pool | Slots |
|---|---|
| `mp_viewweap` | 6 |
| `mp_viewarm` | 4 |
| `mp_worldweap` | 52 (50 in 1.4), and 2 times that in the virtual lobby |
| `mp_char_shirt`, `mp_char_head`, `mp_char_gloves` | up to 18 each |

All slots of a pool have the size of its largest zone. One large view model makes all 6 slots larger.

### Load and unload

- The server sends the zones that each player needs (`SV_StreamSync`, 0x566080). The current weapon is first. The other weapons of the inventory follow in order until the slots are full.
- Each zone has a reference count. The game frees a zone when the count is 0 (0x76700). It frees zones before it loads new ones.
- The database thread loads the zones, so the game does not stop (0x76180).
- In a match, a weapon stays hidden until its zone is loaded (0x75470).
- The `_loading` models are only for the weapon preview in the lobby. `maps/mp/_vl_cac.gsc` uses them. No model shows in their place in a match.

### Content of a zone

A stock `_tr` zone holds `xmodel` and `xmodelsurfs` assets, and a rawfile with the name of the zone. Materials and techsets are references. The zone holds no images, animations, sounds or weapon definitions. These stay in memory.

### The list

`DB_TryAllocTransientPools` (0x39A2F0) reads `transient/<zone>.asslist` and `transient/patch_<zone>.asslist`. All numbers are little-endian:

```
u8   0xFE
u32  pool count
for each pool:
    string  pool name
    u32     slot size
    u32     zone count
    u32[]   zone sizes, largest first
    for each zone:
        string  zone name, 34 characters at most
        u8      asset count
        u32[]   model name hashes
u8   0xFF
```

- The hash starts at 7. For each character: `hash = (hash * 0x1000193) ^ character`.
- The size of a zone is the sum of blocks 1 to 6, with each block aligned to 0x1000. This gives the stock size for all 52 view model zones of `common_mp`.
- Block 0 must be 0x10000 bytes or less.
