"""Super Mario Galaxy 2 for FaceShip Archipelago.

The ids are shared with the game's side (`ap/shared.json`, read by `crates/archipelago`): a location is
`location_base + galaxy index * locations_per_galaxy + scenario`, an item is `item_base + its number`.
"""
import json
import logging
import pkgutil
from dataclasses import dataclass
from typing import Any, Dict, List, Tuple

from BaseClasses import Item, ItemClassification, Location, Region, Tutorial
from Options import Choice, OptionError, OptionList, OptionSet, PerGameCommonOptions, Range, Toggle
from worlds.AutoWorld import WebWorld, World


def _load(name: str) -> dict:
    return json.loads(pkgutil.get_data(__name__, name).decode("utf-8"))


SHARED = _load("shared.json")
DATA = _load("galaxy_data.json")
MEDAL_SCENARIOS = _load("medal_scenarios.json")  # the scenarios in which a galaxy's Comet Medal can be taken (ap/make_medals.py)
GATES = _load("gates.json")  # the star barriers of the world maps (ap/make_gates.py)

GAME = SHARED["game"]
ITEM_BASE = SHARED["item_base"]
LOCATION_BASE = SHARED["location_base"]
PER_GALAXY = SHARED["locations_per_galaxy"]
GALAXIES = SHARED["galaxies"]  # in the shared order: the order is part of the ids
SCENARIOS: Dict[str, int] = DATA["scenarios"]
KINDS: Dict[str, dict] = DATA.get("kinds", {})

POWER_STAR = "Power Star"
GREEN_STAR = "Green Star"
COMET_MEDALS = "Comet Medals"  # the group of the 49 medals, one item for each galaxy: "Comet Medal: <Galaxy>"


COMET_COUNT = sum(1 for _g in GALAXIES if SCENARIOS.get(_g["internal"], 0))  # the medals: one for each galaxy


def medal_item(galaxy: dict) -> str:
    return f"Comet Medal: {galaxy['name']}"



# The medal of each galaxy is a location of its own: the scenario number 50 (the stars are 1 to 6).
MEDAL_SCENARIO = 50
# The Comet Medals each comet asks to appear, by galaxy (the game's GalaxyDataTable; 0 or less: the galaxy has no comet).
COMET_NEED: Dict[str, int] = {row["GalaxyName"]: row["CometAppearMedalNum"] for row in DATA.get("tables", {}).get("GalaxyDataTable.bcsv", [])}
ONE_UP = "1-Up Mushroom"
LIFE_MUSHROOM = "Life Mushroom"  # six health points until the stage is left
HEALTH_REFILL = "Health Refill"  # the health meter filled
STAR_BITS = "50 Star Bits"
STAR_BITS_SMALL = "10 Star Bits"
STAR_BITS_BIG = "100 Star Bits"
STAR_BITS_HUGE = "300 Star Bits"
STAR_BITS_MAX = "500 Star Bits"
STAR_BITS_GIANT = "1000 Star Bits"
ONE_UP_THREE = "3 1-Up Mushrooms"
VICTORY = "Victory"
# The traps (fillers that hurt): the game applies each one when Mario can take it.
TRAPS = ["Fire Trap", "Shock Trap", "Freeze Trap", "Spike Trap", "Star Bit Thief", "Quake Trap", "Confusion Trap"]
WORLD_NAMES = {1: "World 1", 2: "World 2", 3: "World 3", 4: "World 4", 5: "World 5", 6: "World 6", 7: "World S"}
KEY_NAMES = {world: f"{name} Key" for world, name in WORLD_NAMES.items()}
# The transformations that can be locked: each one is an item (the game blocks the power-up, or Yoshi, until it is received).
TRANSFORMATIONS = ["Bee Mushroom", "Boo Mushroom", "Spring Mushroom", "Fire Flower", "Rock Mushroom", "Cloud Flower", "Rainbow Star",
                   "Yoshi", "Dash Pepper", "Blimp Fruit", "Bulb Berry", "Spin Drill"]

# What each star needs when its form is locked (`unlock_transformations`), by galaxy and scenario (1..n, the Green Stars are the last ones).
# Mario Wiki's order of the missions is the one of the scenarios. `all` stands for every scenario of the galaxy.
_B, _BO, _SP, _FI, _RO, _CL, _RA, _YO, _DA, _BL, _BU, _DR = ("Bee Mushroom", "Boo Mushroom", "Spring Mushroom", "Fire Flower", "Rock Mushroom",
    "Cloud Flower", "Rainbow Star", "Yoshi", "Dash Pepper", "Blimp Fruit", "Bulb Berry", "Spin Drill")
STAR_FORMS: Dict[str, Dict[Any, List[str]]] = {
    "YosshiHomeGalaxy": {1: [_YO], 2: [_YO], 3: [_RA], 6: [_YO]},
    "DigMineGalaxy": {"all": [_DR]},
    "MokumokuValleyGalaxy": {1: [_CL], 2: [_CL], 4: [_CL], 5: [_CL], 6: [_CL]},
    "AbekobeGalaxy": {"all": [_FI]},
    "HomeCenterGalaxy": {3: [_CL]},
    "BigWaterFallGalaxy": {"all": [_YO, _DA]},
    "GoroRockGalaxy": {1: [_RO], 2: [_RO], 3: [_RO], 4: [_RO], 6: [_RO]},
    "FlowerHighlandGalaxy": {1: [_B], 3: [_B], 4: [_B]},
    "BigTree2Galaxy": {1: [_YO, _BL], 4: [_YO, _BL], 5: [_YO, _BL]},
    "CloudGardenGalaxy": {1: [_CL], 3: [_CL], 4: [_CL], 5: [_CL], 6: [_CL]},
    "GhostConveyorGalaxy": {1: [_YO, _BU]},
    "WhiteSnowGalaxy": {1: [_FI], 4: [_FI], 5: [_FI], 2: [_RO]},
    "KoopaJrLv2Galaxy": {"all": [_YO]},
    "OmoteuLandGalaxy": {2: [_DR], 3: [_DR]},
    "TropicalResortGalaxy": {1: [_YO, _BL], 3: [_YO, _DA], 4: [_YO], 5: [_YO], 2: [_CL], 6: [_CL]},
    "WanwanFactoryGalaxy": {2: [_SP], 6: [_SP]},
    "MysteryCandyGalaxy": {"all": [_YO, _BU]},
    "HoneyBeeVillageGalaxy": {1: [_B], 3: [_B], 4: [_B]},
    "QuicksandGalaxy": {1: [_FI]},
    "KachikochiLavaGalaxy": {2: [_RA], 4: [_CL], 6: [_CL]},
    "TeresaLabyrinthGalaxy": {2: [_BO]},
    "ChaosGravityGalaxy": {2: [_FI]},
    "VsKoopaJrLv3Galaxy": {1: [_CL], 2: [_CL]},
    "TwisterTowerGalaxy": {2: [_RO], 3: [_RO], 6: [_RO]},
    "LongForCastleGalaxy": {2: [_CL], 3: [_CL], 6: [_CL]},
    "MemoryRoadGalaxy": {1: [_YO, _BL], 3: [_YO, _BL], 4: [_YO, _BL]},
    "VsKoopaLv3Galaxy": {1: [_DR, _YO, _DA, _CL], 2: [_DR, _YO, _DA, _CL], 4: [_DR, _CL]},
    "SecretAthleticGalaxy": {3: [_CL], 4: [_CL]},
    "DimensionBigCastleGalaxy": {"all": [_YO, _CL]},
    "MagicGalaxy": {"all": [_FI]},  # Battle Belt: every star asks to beat all the enemies
}


def forms_for(internal: str, scenario: int) -> List[str]:
    rule = STAR_FORMS.get(internal, {})
    return rule.get("all", []) + rule.get(scenario, [])


# What each Comet Medal needs when a form is locked (`unlock_transformations`), by galaxy: the forms that take the medal of the galaxy.
# Same names as STAR_FORMS. To fill in: a galaxy that is not here has a medal that anyone can take.
MEDAL_FORMS: Dict[str, List[str]] = {
    # The other galaxies (Sky Station, Yoshi Star, Flip-Swap, Rightside Down, ...) have a medal that anyone can take.
    "DigMineGalaxy": [_DR],  # Spin-Dig
    "MokumokuValleyGalaxy": [_CL],  # Fluffy Bluff
    "BigWaterFallGalaxy": [_YO, _DA],  # Hightail Falls
    "GoroRockGalaxy": [_RO],  # Boulder Bowl
    "FlowerHighlandGalaxy": [_B],  # Honeybloom
    "BigTree2Galaxy": [_YO, _BL],  # Tall Trunk
    "CloudGardenGalaxy": [_CL],  # Cloudy Court
    "WhiteSnowGalaxy": [_FI],  # Freezy Flake
    "KoopaJrLv2Galaxy": [_YO],  # Bowser Jr.'s Fearsome Fleet
    "MysteryCandyGalaxy": [_YO, _BU],  # Sweet Mystery
    "HoneyBeeVillageGalaxy": [_B],  # Honeyhop
    "MemoryRoadGalaxy": [_YO, _BL],  # Flash Black
    "VsKoopaLv3Galaxy": [_DR, _CL, _YO, _DA],  # Bowser's Galaxy Generator
    "DimensionBigCastleGalaxy": [_YO, _CL],  # Grandmaster
}

BOWSER_GENERATOR = "VsKoopaLv3Galaxy"  # the end of the normal game
GRANDMASTER = "DimensionBigCastleGalaxy"  # the end of the special world
# The star that ends the game for each goal.
GOAL_STAR = {"bowser": (BOWSER_GENERATOR, 1), "all_stars": (GRANDMASTER, 2)}  # the second star of the Grandmaster Galaxy is its comet
LAST_NORMAL_WORLD = 6


def location_name(galaxy: dict, scenario: int) -> str:
    """"<galaxy> - Star N", with what the star is when the disc's data says so (Green, Hidden, a comet's)."""
    kind = KINDS.get(galaxy["internal"], {}).get(str(scenario), {})
    notes = []
    if kind.get("type") in ("Green", "Hidden"):
        notes.append(kind["type"])
    if kind.get("comet"):
        notes.append(f"{kind['comet']} Comet")
    return f"{galaxy['name']} - Star {scenario}" + (f" ({', '.join(notes)})" if notes else "")


def medal_name(galaxy: dict) -> str:
    return f"{galaxy['name']} - Comet Medal"


def location_code(index: int, scenario: int) -> int:
    return LOCATION_BASE + index * PER_GALAXY + scenario


item_name_to_id = {name: ITEM_BASE + number for name, number in SHARED["items"].items()}
SHOP_BASE = SHARED["shop_base"]
SHOP_MAX = SHARED["shop_max"]


def shop_name(n: int) -> str:
    return f"Luma Shop - Item {n}"


location_name_to_id: Dict[str, int] = {}
for _index, _galaxy in enumerate(GALAXIES):
    for _n in range(1, SCENARIOS.get(_galaxy["internal"], 0) + 1):
        location_name_to_id[location_name(_galaxy, _n)] = location_code(_index, _n)

STAR_LOCATIONS = len(location_name_to_id)
for _index, _galaxy in enumerate(GALAXIES):
    if SCENARIOS.get(_galaxy["internal"], 0):
        location_name_to_id[medal_name(_galaxy)] = location_code(_index, MEDAL_SCENARIO)
for _n in range(1, SHOP_MAX + 1):
    location_name_to_id[shop_name(_n)] = SHOP_BASE + _n

BY_INTERNAL = {g["internal"]: (i, g) for i, g in enumerate(GALAXIES)}

# The music that the music shuffle moves around (the names of the game's sound ids, without their family): the galaxies, the
# world maps, the ship and the title screen. FaceShip Archipelago has the same list.
MUSIC_PIECES = [
    "SMG2_GALAXY_02",
    "SMG2_GALAXY_03",
    "SMG2_GALAXY_04",
    "SMG2_GALAXY_07",
    "SMG2_GALAXY_01",
    "SMG2_GALAXY_05",
    "SMG2_GALAXY_08",
    "SMG2_GALAXY_09",
    "SMG2_GALAXY_11",
    "SMG2_GALAXY_12",
    "SMG2_GALAXY_15",
    "SMG2_GALAXY_18",
    "SMG2_GALAXY_13",
    "SMG2_GALAXY_14",
    "SMG2_GALAXY_16",
    "SMG2_GALAXY_17",
    "SMG2_GALAXY_19",
    "SMG2_GALAXY_10",
    "SMG2_GALAXY_06",
    "SMG2_GALAXY_20",
    "SMG2_GALAXY_21",
    "SMG2_GALAXY_22",
    "SMG2_GALAXY_25",
    "SMG2_GALAXY_23",
    "SMG2_GALAXY_26",
    "SMG2_GALAXY_27",
    "SMG2_GALAXY_28",
    "SMG2_GALAXY_29",
    "SMG2_GALAXY_30",
    "SMG2_GALAXY31",
    "SMG2_GALAXY_32",
    "SMG_GALAXY_01",
    "SMG_GALAXY_14",
    "SMG_GALAXY_28",
    "SMG2_WORLDMAP_05",
    "SMG2_WORLDMAP_06",
    "SMG2_WORLDMAP_00",
    "SMG2_WORLDMAP_03",
    "SMG2_WORLDMAP_04",
    "SMG2_WORLDMAP_07",
    "SMG2_WORLDMAP_08",
    "SMG2_MARIO_SHIP01",
    "SMG2_MARIO_SHIP02",
    "SMG2_MARIO_SHIP03",
    "TITLE"
]

# The skies that the sky shuffle moves around (the model of each, `ObjectData/<name>.arc`): the sky of the title screen and the
# ones of the galaxies mix together, and the skies of the world maps mix among themselves.
SKIES = [
    "BeyondGalaxySky", "BeyondHellValleySky", "BeyondHorizonSky", "BeyondOrbitSky", "BeyondPhantomSky", "BeyondSandNightSky",
    "BeyondSandSky", "BeyondSummerSky", "BeyondTitleSky", "BigFallSky", "BrightGalaxySky", "CloudSky", "DarkSpaceStormSky",
    "FineAndStormSky", "GalaxySky", "GoodWeatherSky", "HalfGalaxySky", "HolePlanetInsideSky", "MagmaMonsterSky", "MemoryRoadSky",
    "MilkyWaySky", "PhantomSky", "SummerSky",
]
WORLD_MAP_SKIES = [f"WorldMap0{n}Sky" for n in range(1, 8)]


class SMG2Item(Item):
    game = GAME


class SMG2Location(Location):
    game = GAME


# --- options -------------------------------------------------------------------------------------------------------
class Goal(Choice):
    """What ends the game.
    bowser: take the Grand Star of Bowser's Galaxy Generator. No Green Stars in the game; a comet star asks for the Comet Medal of its galaxy.
    all_stars: every star (Power and Green) and every Comet Medal are items; take the second star of the Grandmaster Galaxy (its comet).
    green_stars: only the 120 Green Stars are items; all the Power Stars count as taken (see green_goal for how it ends)."""
    display_name = "Goal"
    option_bowser = 0
    option_all_stars = 1
    option_green_stars = 2
    alias_grandmaster = 1
    default = 0


class GreenGoal(Choice):
    """With `goal: green_stars`, what ends the game.
    last_green_star: taking the 120th Green Star (all the Power Stars, the two of the Grandmaster Galaxy too, count as taken).
    grandmaster_comet: taking the second star of the Grandmaster Galaxy. The 48 other Comet Medals are given at the start, the one of the
    Grandmaster Galaxy is an item, and the two stars of the Grandmaster Galaxy are places of the multiworld (the other 120 Power Stars count as taken)."""
    display_name = "Green Stars Goal"
    option_last_green_star = 0
    option_grandmaster_comet = 1
    default = 0


class BowserStars(Range):
    """With `goal: bowser`, the Power Stars that the way to Bowser's Galaxy Generator asks (the last barrier before the galaxy). 'random' works."""
    display_name = "Stars Before Bowser"
    range_start = 0
    range_end = 120
    default = 70


class ShuffleGalaxies(Choice):
    """Shuffles the galaxies (a galaxy takes the place of another one on the ship).
    off: every galaxy stays in its place.
    inside_world: a galaxy takes the place of another one of its world.
    all_worlds: a galaxy can take the place of any other one, in any world.
    Bowser's Galaxy Generator stays in place unless the goal is grandmaster, and the Grandmaster Galaxy stays in place
    unless the goal is bowser."""
    display_name = "Shuffle Galaxies"
    option_off = 0
    option_inside_world = 1
    option_all_worlds = 2
    alias_false = 0
    alias_true = 1
    default = 0


class WorldUnlock(Choice):
    """How the worlds open.
    stars: a world opens when you have the Power Stars asked by `star_requirements`.
    keys: each world has a Key among the items (the world you start in has its key at the start)."""
    display_name = "World Unlock"
    option_stars = 0
    option_keys = 1
    default = 0


class StartingWorld(Choice):
    """The world you can enter at the start, with `world_unlock: keys` (the others need their key). `random_world` (or `random`) picks one at generation."""
    display_name = "Starting World"
    option_world_1 = 1
    option_world_2 = 2
    option_world_3 = 3
    option_world_4 = 4
    option_world_5 = 5
    option_world_6 = 6
    option_world_s = 7
    option_random_world = 8
    default = 1


class StarRequirements(Choice):
    """With `world_unlock: stars`, how many Power Stars each world asks.
    vanilla: the game's own order (the boss of the world before, and for the special world all the Power Stars).
    custom: the numbers of `world_star_requirements`.
    shuffled: random numbers that grow from world to world, kept low enough to be reachable."""
    display_name = "Star Requirements"
    option_vanilla = 0
    option_custom = 1
    option_shuffled = 2
    default = 0


class WorldStarRequirements(OptionList):
    """With `star_requirements: custom`, the Power Stars each world asks, worlds 1 to 7 (the last is the special world).
    A list of 7 numbers."""
    display_name = "World Star Requirements"
    default = [0, 5, 15, 30, 45, 65, 90]


LUMA_VANILLA = [300, 700, 1000, 1200, 1500, 1800, 2000]  # the Star Bits the Hungry Lumas of the world maps ask, worlds 1 to 7
LUMA_PRESETS = {
    "random_low": (0.30, 0.70),
    "random_medium": (0.80, 1.20),
    "random_high": (1.20, 1.80),
}


class HungryLumas(Choice):
    """The Star Bits that the 7 Hungry Lumas of the world maps ask (one per world; the ones that open a road, not the ones inside the galaxies).
    vanilla: the game's numbers (300, 700, 1000, 1200, 1500, 1800 and 2000).
    custom: the numbers of `hungry_luma_requirements`.
    random_low / random_medium / random_high: random numbers, lower than / around / higher than the game's, in the order of the worlds."""
    display_name = "Hungry Lumas"
    option_vanilla = 0
    option_custom = 1
    option_random_low = 2
    option_random_medium = 3
    alias_random_classic = 3
    option_random_high = 4
    default = 0


class HungryLumaRequirements(OptionList):
    """With `hungry_lumas: custom`, the Star Bits each Hungry Luma asks, worlds 1 to 7 (the last is the special world). 7 numbers."""
    display_name = "Hungry Luma Requirements"
    default = list(LUMA_VANILLA)


class PowerStars(Range):
    """How many Power Stars are among the items."""
    display_name = "Power Stars"
    range_start = 60
    range_end = 120
    default = 120


class GreenStarsNeeded(Range):
    """With `goal: green_stars`, how many of the Green Stars of the game (`green_stars`) you have to take to finish (0: all of them). The other
    Green Stars stay places of the multiworld, to take or not."""
    display_name = "Green Stars Needed"
    range_start = 0
    range_end = 120
    default = 0


class GreenStarsMode(Choice):
    """How many Green Stars the game has, and who decides. The seed then picks WHICH Green Stars they are (among the 120): only those are
    places of the multiworld, and the others are not shown in the game (not on the star select, not in the tracker).
    custom: the number of `green_stars` (with `goal: green_stars`, 0 means all 120).
    random_low: the seed picks a number from 1 to 40.
    random_medium: the seed picks a number from 1 to 120.
    random_high: the seed picks a number from 80 to 120.
    With `goal: all_stars` every Green Star is in the game, whatever this says."""
    display_name = "Green Stars Mode"
    option_custom = 0
    option_random_low = 1
    option_random_medium = 2
    option_random_high = 3
    default = 0


class GreenStars(Range):
    """With `green_stars_mode: custom`, how many Green Stars the game has, picked by the seed among the 120 (0: none with the Bowser goal, all 120 with `goal: green_stars`).
    They are places of the multiworld, and the select shows them; their items are among the multiworld's. The other Green Stars are not in the game."""
    display_name = "Green Stars"
    range_start = 0
    range_end = 120
    default = 0


class UnlockTransformations(OptionSet):
    """The transformations that stay locked until their item is received (the others work from the start). A locked power-up cannot be
    picked up and Mario cannot ride a locked Yoshi. Use `all` for every one, or list them: Bee Mushroom, Boo Mushroom, Spring Mushroom,
    Fire Flower, Rock Mushroom, Cloud Flower, Rainbow Star, Yoshi, Dash Pepper, Blimp Fruit, Bulb Berry. Empty: nothing is locked."""
    display_name = "Unlock Transformations"
    valid_keys = frozenset(["all"] + TRANSFORMATIONS)
    default = frozenset()


class TrapPercentage(Range):
    """Of the items that fill your own world's locations after the stars, the share that are traps (a trap that cannot start yet, because
    Mario is hurt or in a cutscene, waits until it can). Fire (Mario burns), Shock (an electric shock), Freeze (Mario is frozen) and Spike
    (a hit that hurts) each cost a health point, so one can take a life; Star Bit Thief takes up to 50 Star Bits; Quake shakes the camera
    for ten seconds; Confusion inverts the control stick for twenty seconds. Trap Types picks which ones can come."""
    display_name = "Trap Percentage"
    range_start = 0
    range_end = 100
    default = 0


class TrapTypes(OptionSet):
    """The traps that can fill the Trap Percentage: any of Fire Trap, Shock Trap, Freeze Trap, Spike Trap, Star Bit Thief, Quake Trap,
    Confusion Trap. All by default."""
    display_name = "Trap Types"
    valid_keys = frozenset(TRAPS)
    default = frozenset(TRAPS)


class CometMedals(Toggle):
    """The 49 Comet Medals are items and places of the multiworld (the comet of a galaxy appears when its medal is received).
    off: the medals stay the game's own (taking the medal of a galaxy opens the comet of that galaxy at once, and the client says so);
    they are no places and no items. With `goal: green_stars` and `green_goal: grandmaster_comet` the medals are always in the
    multiworld (the goal needs them)."""
    display_name = "Comet Medals In The Multiworld"
    default = True


class ShopItems(Range):
    """How many items the Luma Shop sells. The Luma on the Starship's deck opens it: each shelf is a location that holds an item of the
    multiworld and costs Star Bits."""
    display_name = "Shop Items"
    range_start = 1
    range_end = 20
    default = 8


class ShopMinPrice(Range):
    """The Star Bits the cheapest shelf of the shop costs."""
    display_name = "Shop Minimum Price"
    range_start = 5
    range_end = 5000
    default = 100


class ShopMaxPrice(Range):
    """The Star Bits the dearest shelf of the shop costs (the shelves in between grow evenly from the lowest price)."""
    display_name = "Shop Maximum Price"
    range_start = 5
    range_end = 9999
    default = 2000


class ShuffleMusic(Toggle):
    """Shuffles the music: the pieces of the galaxies, of the world maps, of the ship and of the title screen trade places."""
    display_name = "Shuffle Music"


class ShuffleSkyboxes(Toggle):
    """Shuffles the skies: the ones of the galaxies and of the title screen trade places, and so do the ones of the world maps."""
    display_name = "Shuffle Skyboxes"


class MarioColor(Choice):
    """The color of Mario's outfit (`random_color`, or `random`, picks one at generation)."""
    display_name = "Mario Color"
    option_default = 0
    option_red = 2
    option_green = 3
    option_blue = 4
    option_yellow = 5
    option_purple = 6
    option_orange = 7
    option_pink = 8
    option_black = 9
    option_white = 10
    option_random_color = 11
    default = 0


class LuigiColor(MarioColor):
    """The color of Luigi's outfit."""
    display_name = "Luigi Color"


@dataclass
class SMG2Options(PerGameCommonOptions):
    goal: Goal
    green_goal: GreenGoal
    bowser_stars: BowserStars
    power_stars: PowerStars
    green_stars_mode: GreenStarsMode
    green_stars: GreenStars
    green_stars_needed: GreenStarsNeeded
    world_unlock: WorldUnlock
    star_requirements: StarRequirements
    world_star_requirements: WorldStarRequirements
    shuffle_galaxies: ShuffleGalaxies
    shuffle_music: ShuffleMusic
    shuffle_skyboxes: ShuffleSkyboxes
    starting_world: StartingWorld
    hungry_lumas: HungryLumas
    hungry_luma_requirements: HungryLumaRequirements
    unlock_transformations: UnlockTransformations
    trap_percentage: TrapPercentage
    trap_types: TrapTypes
    comet_medals: CometMedals
    shop_items: ShopItems
    shop_min_price: ShopMinPrice
    shop_max_price: ShopMaxPrice
    mario_color: MarioColor
    luigi_color: LuigiColor


class SMG2Web(WebWorld):
    theme = "ocean"
    tutorials = [Tutorial("Setup Guide", "How to play Super Mario Galaxy 2 with FaceShip Archipelago.", "English", "setup_en.md", "setup/en", ["FaceShip Archipelago contributors"])]


class SMG2World(World):
    """Super Mario Galaxy 2, on PC with FaceShip Archipelago: every star is a check, and the stars you need come from the multiworld."""
    game = GAME
    web = SMG2Web()
    options_dataclass = SMG2Options
    options: SMG2Options
    topology_present = False
    item_name_to_id = item_name_to_id
    item_name_groups = {COMET_MEDALS: {medal_item(g) for g in GALAXIES if SCENARIOS.get(g["internal"], 0)}}
    location_name_to_id = location_name_to_id
    required_client_version = (0, 5, 0)

    # filled by generate_early
    galaxy_slots: Dict[str, str]  # the galaxy that is in the place of each galaxy of the ship
    music: Dict[str, str]  # the piece of music that plays in place of each piece
    skies: Dict[str, str]  # the sky that is shown in place of each sky
    star_needs: Dict[int, int]  # world -> Power Stars needed (with world_unlock: stars)
    gate_needs: List[int]  # the Power Stars each star barrier of the world maps asks (in the order of gates.json)
    luma_needs: List[int]  # the Star Bits each Hungry Luma of the world maps asks (worlds 1 to 7)
    first_world: int
    outfits: Dict[str, str]  # the color of Mario's and of Luigi's outfit (`random` already drawn)

    @staticmethod
    def interpret_slot_data(slot_data: Dict[str, Any]) -> Dict[str, Any]:
        """Universal Tracker: what the seed drew (Green Stars, galaxies, requirements..) is what its copy of the world is made with."""
        return slot_data

    def generate_early(self) -> None:
        self.clear_cache: Dict[str, List[Tuple[str, ...]]] = {}
        o = self.options
        # Universal Tracker makes the world again with the slot data of the game: what the seed drew is then not drawn again.
        again = getattr(self.multiworld, "re_gen_passthrough", {}).get(self.game) or {}
        if not DATA.get("verified"):
            raise OptionError(
                f"{self.player_name}: this APWorld has no star counts from a disc. Run ap-dump on your disc and ap/make_data.py "
                "(see docs/ARCHIPELAGO.md)."
            )
        if len(o.world_star_requirements.value) != 7:
            raise OptionError(f"{self.player_name}: world_star_requirements needs 7 numbers (worlds 1 to 7).")
        keys = 6 if o.world_unlock == WorldUnlock.option_keys else 0  # the key of the starting world is given at the start
        self.locked_forms = list(TRANSFORMATIONS) if "all" in o.unlock_transformations.value else [t for t in TRANSFORMATIONS if t in o.unlock_transformations.value]
        keys += len(self.locked_forms)  # their items take places too
        goal = o.goal.value
        self.green_only = goal == Goal.option_green_stars
        self.all_stars = goal == Goal.option_all_stars
        self.gm_goal = self.all_stars or (self.green_only and o.green_goal == GreenGoal.option_grandmaster_comet)
        # The Green Stars of the game: how many (the player's number, or the seed's pick), then which ones (the seed's pick among all of them).
        all_greens = [(g["internal"], n) for g in GALAXIES for n in range(1, SCENARIOS.get(g["internal"], 0) + 1)
                      if KINDS.get(g["internal"], {}).get(str(n), {}).get("type") == "Green"]
        mode = o.green_stars_mode.value
        if self.all_stars:
            green_count = len(all_greens)
        elif mode == GreenStarsMode.option_random_low:
            green_count = self.random.randint(1, 40)
        elif mode == GreenStarsMode.option_random_medium:
            green_count = self.random.randint(1, len(all_greens))
        elif mode == GreenStarsMode.option_random_high:
            green_count = self.random.randint(80, len(all_greens))
        else:
            green_count = o.green_stars.value or (len(all_greens) if self.green_only else 0)
        green_count = max(0, min(green_count, len(all_greens)))
        self.green_chosen = set(self.random.sample(all_greens, green_count)) if green_count < len(all_greens) else set(all_greens)
        if again:
            by_code = {location_code(i, n): (g["internal"], n) for i, g in enumerate(GALAXIES) for n in range(1, SCENARIOS.get(g["internal"], 0) + 1)}
            self.green_chosen = {by_code[code] for code in again.get("green_locations", []) if code in by_code}
        if mode != GreenStarsMode.option_custom and not self.all_stars:
            logging.info(f"{self.player_name}: the seed picked {green_count} Green Stars for the game.")
        self.green_in_game = bool(self.green_chosen)  # (with the Bowser goal and 0 Green Stars, there are none in the game)
        # the Green Stars are places (and, but with the Power Stars given, items) of the game
        # The medals: all of them are items and places, except with the Green Stars alone (the 48 are given with the Grandmaster comet goal,
        # and the one of the Grandmaster Galaxy is then the only item and place).
        # (With the option off the medals are the game's own; the Grandmaster comet goal of the Green Stars needs them in the multiworld.)
        self.medals = bool(o.comet_medals.value) or (self.green_only and self.gm_goal)
        self.comet_vanilla = not self.medals
        self.medals_given = [g["internal"] for g in GALAXIES if SCENARIOS.get(g["internal"], 0) and g["internal"] != GRANDMASTER] if (self.green_only and self.gm_goal) else []
        # A comet Green Star whose galaxy has no medal to take (the medal is in no star of the pool) could never be reached: it is dropped.
        self.green_chosen = {(g, n) for (g, n) in self.green_chosen if not self.is_comet_star(g, n) or g in self.medals_given or g == GRANDMASTER or self.medal_takeable(g)}
        # A medal is in the multiworld only if its galaxy can be gone into: with the Green Stars alone, a galaxy with no star in the pool has no
        # star on the select, so its medal cannot be taken.
        self.medals_in_pool = [g["internal"] for g in GALAXIES if SCENARIOS.get(g["internal"], 0) and g["internal"] not in self.medals_given and self.medal_takeable(g["internal"])] if self.medals else []
        self.n_locations = sum(1 for g in GALAXIES for n in range(1, SCENARIOS.get(g["internal"], 0) + 1) if self.star_exists(g["internal"], n))
        self.n_locations += sum(1 for g in GALAXIES if self.medal_exists(g["internal"]))
        # The items that must be places of their own (stars, keys, forms, medals) take the shelves of the shop when the galaxies are too few.
        # (the stars of the last world are out of reach while the others are collected: they are no room for the stars that open it)
        last_world = max(g["world"] for g in GALAXIES)
        behind = sum(1 for g in GALAXIES if g["world"] == last_world for n in range(1, SCENARIOS.get(g["internal"], 0) + 1) if self.star_exists(g["internal"], n))
        wanted = keys + len(self.medals_in_pool) + (len(self.green_chosen) if self.green_only else min(o.power_stars.value, 120) + (len(self.green_chosen) if self.all_stars else 0)) + 3 + behind
        if self.n_locations + o.shop_items.value < wanted:
            more = min(20, wanted - self.n_locations)
            logging.warning(f"{self.player_name}: shop_items raised from {o.shop_items.value} to {more}: the items need the places.")
            o.shop_items.value = max(o.shop_items.value, more)
        self.n_locations += o.shop_items.value
        room = self.n_locations - keys - len(self.medals_in_pool)
        if self.green_only:
            # The Power Stars count as taken (they are given at the start: 120, and the two of the Grandmaster Galaxy unless they are places);
            # the Green Stars are the items.
            self.power_given = 120 + (0 if self.gm_goal else SCENARIOS.get(GRANDMASTER, 0))
            o.power_stars.value = 120
            o.green_stars.value = len(self.green_chosen)
            self.power_in_pool, self.green_in_pool = 0, o.green_stars.value
            if self.green_in_pool > room:
                raise OptionError(f"{self.player_name}: the Green Stars do not fit in the places of the multiworld (shop_items too low?).")
        else:
            self.power_given = 0
            if self.all_stars:
                # The Grandmaster Galaxy wants every star of the items, so they are all in. They have to fit in the other galaxies
                # (the stars of the Grandmaster Galaxy cannot open it) with some room to spare, or a world alone could not be made.
                room -= SCENARIOS.get(GRANDMASTER, 0) + 10  # its stars and some room
                o.power_stars.value = min(120, self.stars_of_kind("Normal") + self.stars_of_kind("Hidden"), room)
                o.green_stars.value = max(0, min(len(self.green_chosen), room - o.power_stars.value))
            else:
                o.green_stars.value = len(self.green_chosen)  # (0 when there are none in the game)
            if o.power_stars.value + o.green_stars.value > room:
                # more items than places for them: the Green Stars give way first, then the Power Stars
                green = max(0, room - o.power_stars.value)
                logging.warning(f"{self.player_name}: {o.power_stars.value + o.green_stars.value} star items (plus {keys} keys) do not fit in "
                                f"{self.n_locations} places: green_stars lowered from {o.green_stars.value} to {green}.")
                o.green_stars.value = green
                if o.power_stars.value > room:
                    o.power_stars.value = room
            if goal == Goal.option_bowser and o.bowser_stars.value > o.power_stars.value:
                logging.warning(f"{self.player_name}: bowser_stars {o.bowser_stars.value} lowered to the {o.power_stars.value} Power Stars of the items.")
                o.bowser_stars.value = o.power_stars.value
            self.power_in_pool, self.green_in_pool = o.power_stars.value, o.green_stars.value
        if o.world_unlock == WorldUnlock.option_stars and o.star_requirements == StarRequirements.option_custom:
            for world, need in enumerate(o.world_star_requirements.value, 1):
                if int(need) > self.star_total():
                    raise OptionError(f"{self.player_name}: world {world} asks {need} stars but there are only {self.star_total()} among the items.")
            # With the worlds opened by stars the walk is world 1, 2, 3...: asks that do not grow along it put a far world before the near ones.
            asks = [int(n) for n in o.world_star_requirements.value[1:]]
            if any(b < a for a, b in zip(asks, asks[1:])):
                logging.warning(f"{self.player_name}: world_star_requirements do not grow from world to world in the order the worlds are visited "
                                f"({asks}): some worlds will open before the ones that come first.")
        # `random` picks at generation (the seed decides).
        start = o.starting_world.value if o.starting_world != StartingWorld.option_random_world else self.random.randint(1, 7)
        self.first_world = start if o.world_unlock == WorldUnlock.option_keys else 1
        self.outfits = {}
        for who, option in (("mario", o.mario_color), ("luigi", o.luigi_color)):
            colors = [v for v in MarioColor.options.values() if v not in (MarioColor.option_default, MarioColor.option_random_color)]
            value = option.value if option != MarioColor.option_random_color else self.random.choice(colors)
            self.outfits[who] = MarioColor.name_lookup[value]
        self.galaxy_slots = self.shuffled_galaxies()
        self.music = self.shuffled(MUSIC_PIECES) if o.shuffle_music else {}
        self.skies = {**self.shuffled(SKIES), **self.shuffled(WORLD_MAP_SKIES)} if o.shuffle_skyboxes else {}
        self.star_needs = self.stars_per_world()
        self.gate_needs = self.stars_per_gate()
        if goal == Goal.option_bowser:
            self.gate_needs[8] = o.bowser_stars.value  # the last barrier on the way to Bowser's Galaxy Generator
        self.luma_needs = self.star_bits_per_luma()
        if again:
            self.first_world = again.get("starting_world", self.first_world)
            self.galaxy_slots = again.get("galaxy_slots", self.galaxy_slots)
            self.music = again.get("music", self.music)
            self.skies = again.get("skies", self.skies)
            if o.world_unlock == WorldUnlock.option_stars and len(again.get("world_star_requirements", [])) == 7:
                self.star_needs = {w: again["world_star_requirements"][w - 1] for w in range(1, 8)}
            self.gate_needs = again.get("star_gates", self.gate_needs)
            self.luma_needs = again.get("hungry_lumas", self.luma_needs)

    def star_base(self, internal: str, n: int) -> bool:
        """The star is a place of the multiworld (with the Green Stars alone only these and the two of the Grandmaster Galaxy count)."""
        if KINDS.get(internal, {}).get(str(n), {}).get("type") == "Green":
            return (internal, n) in self.green_chosen
        if self.green_only:
            return internal == GRANDMASTER and self.gm_goal
        return True

    def is_comet_star(self, internal: str, n: int) -> bool:
        return bool(KINDS.get(internal, {}).get(str(n), {}).get("comet"))

    def star_exists(self, internal: str, n: int) -> bool:
        """...and a comet star needs the medal of its galaxy, which has to be takeable in a star that is not a comet one."""
        if not self.star_base(internal, n):
            return False
        if self.is_comet_star(internal, n) and internal != GRANDMASTER and internal not in self.medals_given:
            return self.medal_takeable(internal)
        return True

    def has_star(self, internal: str) -> bool:
        """The galaxy has a star in the multiworld (so the player can go into it)."""
        return any(self.star_exists(internal, n) for n in range(1, SCENARIOS.get(internal, 0) + 1))

    def medal_takeable(self, internal: str) -> bool:
        """The Comet Medal is in the scenario of at least one star of the multiworld that is no comet star (a galaxy not in the table has it everywhere)."""
        only = MEDAL_SCENARIOS.get(internal)
        return any(self.star_base(internal, n) and not self.is_comet_star(internal, n) and (only is None or n in only)
                   for n in range(1, SCENARIOS.get(internal, 0) + 1))

    def medal_exists(self, internal: str) -> bool:
        if not SCENARIOS.get(internal, 0) or not self.medals:
            return False
        return internal not in self.medals_given and self.medal_takeable(internal)

    @staticmethod
    def stars_of_kind(kind: str) -> int:
        return sum(1 for rows in KINDS.values() for row in rows.values() if row.get("type") == kind)

    def shuffled(self, names: List[str]) -> Dict[str, str]:
        """A random trade of places among the names: what takes the place of each."""
        other = list(names)
        self.random.shuffle(other)
        return dict(zip(names, other))

    def shuffled_galaxies(self) -> Dict[str, str]:
        """For each galaxy of the ship, the galaxy found in its place (inside each world or in all of them), except the ones the goal keeps."""
        slots = {g["internal"]: g["internal"] for g in GALAXIES}
        if not self.options.shuffle_galaxies.value:
            return slots
        fixed = set()
        if self.gm_goal:
            fixed.add(GRANDMASTER)
        else:
            fixed.add(BOWSER_GENERATOR)
        if self.options.shuffle_galaxies == ShuffleGalaxies.option_all_worlds:
            groups = [[g["internal"] for g in GALAXIES if SCENARIOS.get(g["internal"])]]
        else:
            groups = [[g["internal"] for g in GALAXIES if g["world"] == world and SCENARIOS.get(g["internal"])] for world in range(1, 8)]
        for names in groups:
            free = [n for n in names if n not in fixed]
            shuffled = list(free)
            self.random.shuffle(shuffled)
            slots.update(dict(zip(free, shuffled)))
        return slots

    def locations_before(self, world: int) -> int:
        return sum(SCENARIOS.get(g["internal"], 0) for g in GALAXIES if g["world"] < world)

    @property
    def gm_needs_all(self) -> bool:
        """The Grandmaster Galaxy asks for every star, as in the game (every Power Star and every Green Star of the seed)."""
        return self.all_stars or (self.green_only and self.gm_goal)

    def greens_needed(self) -> int:
        """The Green Stars that end the game (the goal's, and what the Grandmaster Galaxy asks): all of the seed, or the player's number."""
        have = len(self.green_chosen)
        wanted = self.options.green_stars_needed.value
        return min(wanted, have) if wanted else have

    def star_total(self) -> int:
        """The stars the barriers and the worlds can ask for: the Power Stars of the items (with the Green Stars alone they are all given, and
        the Green Stars count with them, so the asks go over 120)."""
        return self.options.power_stars.value + (len(self.green_chosen) if self.green_only else 0)

    def has_stars(self, state, need: int) -> bool:
        return (state.count(POWER_STAR, self.player) + (state.count(GREEN_STAR, self.player) if self.green_only else 0)) >= need

    def stars_per_world(self) -> Dict[int, int]:
        o = self.options
        total = self.star_total()
        if o.star_requirements == StarRequirements.option_custom:
            return {w: int(o.world_star_requirements.value[w - 1]) for w in range(1, 8)}
        if o.star_requirements == StarRequirements.option_shuffled:
            needs, last = {1: 0}, 0
            for w in range(2, 8):
                cap = max(1, min(total, self.locations_before(w) // 2))
                last = min(cap, max(last, self.random.randint(0, cap)))
                needs[w] = last
            if self.green_only:
                # (the Power Stars are given: the asks of the worlds go from 120 up, and the Green Stars open them)
                greens = len(self.green_chosen)
                needs = {w: (0 if w == 1 else 120 + round(greens * need / max(1, total))) for w, need in needs.items()}
            return needs
        return {**{w: 0 for w in range(1, 7)}, 7: total}  # vanilla: the boss gates the worlds, the special world wants the stars

    def world_walk(self) -> List[int]:
        """The worlds in the order the player is meant to meet them: the starting world, then the next ones (7 is the special world), wrapping round."""
        first = self.first_world
        return [(first - 1 + i) % 7 + 1 for i in range(7)]

    def along_the_walk(self, sorted_gates: List[int]) -> List[int]:
        """The star barriers (numbers growing in the order of gates.json) handed out so that they grow from the starting world onwards."""
        by_world: Dict[int, List[int]] = {}
        for index, (world, _) in enumerate(GATES["order"]):
            by_world.setdefault(world, []).append(index)
        result, values = [0] * len(sorted_gates), iter(sorted(sorted_gates))
        if self.options.world_unlock == WorldUnlock.option_keys:
            # With the keys the worlds come in any order: the first barrier of every world is among the lowest, the second ones come after, and so on
            # (so that a world whose key comes early does not ask what the last world of a walk would).
            ranked = sorted(((place, rank, index) for rank, world in enumerate(self.world_walk()) for place, index in enumerate(by_world.get(world, []))))
            for _, _, index in ranked:
                result[index] = next(values)
            return result
        for world in self.world_walk():
            for index in by_world.get(world, []):
                result[index] = next(values)
        return result

    def stars_per_gate(self) -> List[int]:
        """The star barriers grow in a straight line from the starting world onwards, or with the keys from the first barrier of each world to the last (from 3 Power Stars to the most the game asks, kept
        reachable with fewer `power_stars`). Only the barrier before Bowser's Galaxy Generator is the player's (`bowser_stars`)."""
        count, top = len(GATES["vanilla"]), min(max(GATES["vanilla"]), self.options.power_stars.value)
        low = 3
        if self.green_only:
            # The 120 Power Stars are given: a barrier under 120 would be open from the start. Here the Green Stars are what opens them, so
            # the barriers climb from just over 120 to nearly all the stars of the seed.
            greens = len(self.green_chosen)
            low = 120 + max(1, greens // 14)
            top = max(low, 120 + max(1, greens * 9 // 10))
        ramp = [max(1, round(low + (top - low) * k / (count - 1))) for k in range(count)]
        return self.along_the_walk(ramp)

    def star_bits_per_luma(self) -> List[int]:
        o = self.options
        if o.hungry_lumas == HungryLumas.option_custom:
            numbers = [int(n) for n in o.hungry_luma_requirements.value]
            if len(numbers) != len(LUMA_VANILLA):
                raise OptionError(f"{self.player_name}: hungry_luma_requirements needs {len(LUMA_VANILLA)} numbers (worlds 1 to 7).")
            if any(n < 0 or n > 99999 for n in numbers):
                raise OptionError(f"{self.player_name}: hungry_luma_requirements: numbers go from 0 to 99999.")
            return numbers
        if o.hungry_lumas == HungryLumas.option_vanilla:
            return self.along_the_luma_walk(LUMA_VANILLA)
        low, high = LUMA_PRESETS[o.hungry_lumas.current_key]
        return self.along_the_luma_walk([max(10, round(self.random.uniform(low, high) * n / 10) * 10) for n in LUMA_VANILLA])

    def along_the_luma_walk(self, numbers: List[int]) -> List[int]:
        """The Hungry Luma prices (one per world) handed out so that they grow from the starting world onwards."""
        result, values = [0] * len(numbers), iter(sorted(numbers))
        for world in self.world_walk():
            result[world - 1] = next(values)
        return result

    def gate_need(self, slot: str) -> int:
        """The Power Stars needed to go through every barrier on the way to the galaxy of the ship that is called `slot`."""
        # each way to the place is a set of barriers (the roads of a map can be taken either way): the cheapest way is the one that counts
        ways = GATES["needs"].get(slot) or [[]]
        return min(max((self.gate_needs[i] for i in way), default=0) for way in ways)

    def before_slots(self, slot: str) -> List[str]:
        """The places of the ship nearer to the start of the map than `slot`, on the road to it: their galaxies are cleared first."""
        return list(GATES.get("before", {}).get(slot, []))

    def clear_options(self, internal: str) -> List[Tuple[str, ...]]:
        """What clearing the galaxy takes: for each of its stars that is a place of the multiworld, the forms it asks (the galaxy is cleared when
        one star is in hand). A galaxy with no star in the multiworld is not asked for (the game's roads cannot be told by it)."""
        options: List[Tuple[str, ...]] = []
        for n in range(1, SCENARIOS.get(internal, 0) + 1):
            if not self.star_exists(internal, n):
                continue
            kind = KINDS.get(internal, {}).get(str(n), {})
            if kind.get("comet"):
                continue  # a comet star comes after its own medal: it does not open the way
            options.append(tuple(f for f in forms_for(internal, n) if f in self.locked_forms))
        return options

    def cleared(self, state, internal: str) -> bool:
        options = self.clear_cache.get(internal)
        if options is None:
            options = self.clear_cache[internal] = self.clear_options(internal)
        if not options:
            return True
        player = self.player
        return any(all(state.has(f, player) for f in forms) for forms in options)

    # --- logic --------------------------------------------------------------------------------------------------
    def boss_location(self, world: int) -> str:
        """The first star of the galaxy that is at the end of a world (what the Grand Star of the world is taken in)."""
        slot = [g["internal"] for g in GALAXIES if g["world"] == world][-1]
        _, galaxy = BY_INTERNAL[self.galaxy_slots[slot]]
        return location_name(galaxy, 1)

    def boss_galaxy_before(self, world: int):
        """With the stars and the vanilla order, a world also wants the galaxy that ends the world before (its internal name)."""
        o = self.options
        if o.world_unlock == WorldUnlock.option_stars and o.star_requirements == StarRequirements.option_vanilla and world >= 2 and not self.green_only:
            return self.galaxy_slots[[g["internal"] for g in GALAXIES if g["world"] == world - 1][-1]]
        return None

    def world_rule(self, world: int):
        player, o = self.player, self.options
        if world == self.first_world:
            return None
        if o.world_unlock == WorldUnlock.option_keys:
            key = KEY_NAMES[world]
            return lambda state: state.has(key, player)
        need = self.star_needs[world]
        boss = self.boss_galaxy_before(world)
        if boss:
            boss_location = location_name(BY_INTERNAL[boss][1], 1)
            return lambda state: state.can_reach_location(boss_location, player) and self.has_stars(state, need)
        return (lambda state: self.has_stars(state, need)) if need else None

    def create_regions(self) -> None:
        player, o = self.player, self.options
        menu = Region("Menu", player, self.multiworld)
        self.multiworld.regions.append(menu)
        worlds: Dict[int, Region] = {}
        gated = []
        for world in range(1, 8):
            region = Region(WORLD_NAMES[world], player, self.multiworld)
            worlds[world] = region
            self.multiworld.regions.append(region)
            entrance = menu.connect(region, rule=self.world_rule(world))
            if self.boss_galaxy_before(world):
                gated.append((entrance, self.boss_galaxy_before(world)))
        self.gates_on_galaxies = gated
        goal_stage, goal_scenario = self.goal_star()
        place = {galaxy: slot for slot, galaxy in self.galaxy_slots.items()}  # the place of the ship where each galaxy is
        for index, galaxy in enumerate(GALAXIES):
            count = SCENARIOS.get(galaxy["internal"], 0)
            if not count:
                continue
            region = Region(galaxy["name"], player, self.multiworld)
            self.multiworld.regions.append(region)
            rule = None
            gate = self.gate_need(place[galaxy["internal"]])  # the barriers are on the road to the place of the ship, not to the galaxy
            if galaxy["internal"] == GRANDMASTER and self.gm_needs_all:
                # (with the Green Stars alone the barrier counts both kinds, so what the galaxy asks is every star of the seed)
                power, green = (o.power_stars.value if self.green_only else max(o.power_stars.value, gate)), (self.greens_needed() if self.green_only else o.green_stars.value)
                rule = lambda state, power=power, green=green: state.has(POWER_STAR, player, power) and state.has(GREEN_STAR, player, green)
            elif gate:
                rule = lambda state, gate=gate: self.has_stars(state, gate)
            # the galaxies before it on the map are cleared first (the roads open one galaxy after the other)
            earlier = [self.galaxy_slots[x] for x in self.before_slots(place[galaxy["internal"]]) if x in self.galaxy_slots]
            if earlier and galaxy["internal"] != GRANDMASTER:
                base = rule
                rule = lambda state, base=base, earlier=tuple(earlier): (base is None or base(state)) and all(self.cleared(state, e) for e in earlier)
            worlds[BY_INTERNAL[place[galaxy["internal"]]][1]["world"]].connect(region, rule=rule)
            rules: Dict[int, Any] = {}
            for n in range(1, count + 1):
                if not self.star_exists(galaxy["internal"], n):
                    continue
                location = SMG2Location(player, location_name(galaxy, n), location_code(index, n), region)
                need = [f for f in forms_for(galaxy["internal"], n) if f in self.locked_forms]
                comet = bool(KINDS.get(galaxy["internal"], {}).get(str(n), {}).get("comet")) and self.medals
                own = medal_item(galaxy) if comet and galaxy["internal"] != GRANDMASTER else None
                every = COMET_COUNT if comet and galaxy["internal"] == GRANDMASTER else 0  # the Grandmaster comet asks for all the medals
                if need or own or every:
                    location.access_rule = lambda state, need=tuple(need), own=own, every=every: (
                        all(state.has(f, player) for f in need) and (own is None or state.has(own, player)) and (not every or state.has_group(COMET_MEDALS, player, every)))
                    rules[n] = location.access_rule
                region.locations.append(location)
            if self.medal_exists(galaxy["internal"]):
                medal = SMG2Location(player, medal_name(galaxy), location_code(index, MEDAL_SCENARIO), region)
                need = [f for f in MEDAL_FORMS.get(galaxy["internal"], []) if f in self.locked_forms]
                if need:
                    medal.access_rule = lambda state, need=tuple(need): all(state.has(f, player) for f in need)
                region.locations.append(medal)
            if galaxy["internal"] == goal_stage:
                victory = SMG2Location(player, "Game Complete", None, region)
                victory.place_locked_item(SMG2Item(VICTORY, ItemClassification.progression, None, player))
                if goal_scenario in rules:
                    victory.access_rule = rules[goal_scenario]  # the goal is the star itself: what the star asks, the goal asks
                region.locations.append(victory)

        if not goal_stage:
            # the 120th Green Star: all the Green Stars are items, so the game is over when every one of them is in hand
            victory = SMG2Location(player, "Game Complete", None, menu)
            victory.place_locked_item(SMG2Item(VICTORY, ItemClassification.progression, None, player))
            greens = self.greens_needed()
            victory.access_rule = lambda state, greens=greens: state.has(GREEN_STAR, player, greens)
            menu.locations.append(victory)
        shop = Region("Luma Shop", player, self.multiworld)
        self.multiworld.regions.append(shop)
        menu.connect(shop)
        for n in range(1, o.shop_items.value + 1):
            shop.locations.append(SMG2Location(player, shop_name(n), SHOP_BASE + n, shop))

    def goal_star(self):
        """The (galaxy, scenario) whose taking ends the game; ("", 0) when the end is the 120th Green Star."""
        if self.green_only:
            return GOAL_STAR["all_stars"] if self.gm_goal else ("", 0)
        return GOAL_STAR["bowser"] if self.options.goal == Goal.option_bowser else GOAL_STAR["all_stars"]

    def shop_prices(self) -> List[int]:
        """The Star Bits each shelf costs. The prices run from the lowest to the highest, evenly (in fives); they are dealt once the
        multiworld is filled, so that the more important the item of a shelf is, the more it costs: a trap costs the least, then filler,
        then an item that opens the way (a world key, a form), then a useful one, and the stars and medals the most. (All the shelves are in
        the first sphere, so the sphere does not tell them apart: the class of the item does. The keys and forms stay cheap, since they may be
        the only way on and no one should have to save up for them.) Shelves of the same class keep a random order among themselves."""
        o = self.options
        low, high = sorted((o.shop_min_price.value, o.shop_max_price.value))
        count = o.shop_items.value
        if count == 1:
            return [low]
        prices = [max(5, round((low + (high - low) * i / (count - 1)) / 5) * 5) for i in range(count)]

        def weight(number: int) -> int:
            try:
                item = self.multiworld.get_location(shop_name(number), self.player).item
            except KeyError:
                return 1
            if item is None:
                return 1
            if item.advancement:
                if item.name == POWER_STAR or item.name == GREEN_STAR or item.name.startswith("Comet Medal: "):
                    return 4
                return 2  # a key, a form...
            if item.useful:
                return 3
            if item.trap:
                return 0
            return 1

        numbers = list(range(1, count + 1))
        if len({weight(n) for n in numbers}) <= 1:
            return prices  # nothing tells the shelves apart (no item placed yet): the order stays as it is
        self.random.shuffle(numbers)
        numbers.sort(key=weight)  # stable: the shuffled order stays inside a class
        dealt = [0] * count
        for number, price in zip(numbers, sorted(prices)):
            dealt[number - 1] = price
        return dealt

    def set_rules(self) -> None:
        for entrance, boss in self.gates_on_galaxies:
            self.multiworld.register_indirect_condition(self.multiworld.get_region(BY_INTERNAL[boss][1]["name"], self.player), entrance)
        self.multiworld.completion_condition[self.player] = lambda state: state.has(VICTORY, self.player)

    # --- items --------------------------------------------------------------------------------------------------
    def create_item(self, name: str) -> SMG2Item:
        keys = set(KEY_NAMES.values())
        if name in keys or name == POWER_STAR or name.startswith("Comet Medal: ") or name in TRANSFORMATIONS:
            classification = ItemClassification.progression
        elif name == GREEN_STAR:
            classification = ItemClassification.progression if self.options.goal != Goal.option_bowser else ItemClassification.useful
        elif name in TRAPS:
            classification = ItemClassification.trap
        else:
            classification = ItemClassification.filler
        return SMG2Item(name, classification, item_name_to_id[name], self.player)

    def get_filler_item_name(self) -> str:
        return self.random.choices(
            [ONE_UP, ONE_UP_THREE, LIFE_MUSHROOM, HEALTH_REFILL, STAR_BITS_SMALL, STAR_BITS, STAR_BITS_BIG, STAR_BITS_HUGE, STAR_BITS_MAX, STAR_BITS_GIANT],
            weights=[18, 6, 10, 8, 14, 16, 12, 8, 4, 4])[0]

    def get_filler_or_trap(self) -> str:
        """A trap (one of the chosen types) with the chance the Trap Percentage says, a plain filler else."""
        types = [t for t in TRAPS if t in self.options.trap_types.value]
        if types and self.random.random() * 100 < self.options.trap_percentage.value:
            return self.random.choice(types)
        return self.get_filler_item_name()

    def create_items(self) -> None:
        o = self.options
        pool: List[SMG2Item] = [self.create_item(POWER_STAR) for _ in range(self.power_in_pool)]
        pool += [self.create_item(GREEN_STAR) for _ in range(self.green_in_pool)]
        for _ in range(self.power_given):  # the Power Stars that count as taken
            self.multiworld.push_precollected(self.create_item(POWER_STAR))
        for internal in self.medals_given:  # ...and the Comet Medals that are given
            self.multiworld.push_precollected(self.create_item(medal_item(BY_INTERNAL[internal][1])))
        if o.world_unlock == WorldUnlock.option_keys:
            for world, name in KEY_NAMES.items():
                if world == self.first_world:
                    self.multiworld.push_precollected(self.create_item(name))
                else:
                    pool.append(self.create_item(name))
        pool += [self.create_item(name) for name in self.locked_forms]
        pool += [self.create_item(medal_item(BY_INTERNAL[internal][1])) for internal in self.medals_in_pool]
        slots = sum(1 for loc in self.multiworld.get_unfilled_locations(self.player))
        while len(pool) < slots:
            pool.append(self.create_item(self.get_filler_or_trap()))
        self.multiworld.itempool += pool

    # --- the game ------------------------------------------------------------------------------------------------
    def tracker_data(self) -> Dict[str, Any]:
        """What the in-game tracker needs to tell which stars can be taken: the rules of the access, as the logic has them."""
        o = self.options
        place = {galaxy: slot for slot, galaxy in self.galaxy_slots.items()}
        keys_mode = o.world_unlock == WorldUnlock.option_keys
        galaxies: Dict[str, Any] = {}
        for galaxy in GALAXIES:
            internal = galaxy["internal"]
            count = SCENARIOS.get(internal, 0)
            if not count:
                continue
            gate = self.gate_need(place[internal])
            entry: Dict[str, Any] = {"world": BY_INTERNAL[place[internal]][1]["world"], "gate": gate}
            if GATES.get("luma", {}).get(place[internal]):
                entry["luma"] = GATES["luma"][place[internal]]  # "must": the Hungry Luma is on every road; "either": a road without it exists
            if internal == GRANDMASTER and self.gm_needs_all:
                entry["gate"] = o.power_stars.value if self.green_only else max(o.power_stars.value, gate)
                entry["green"] = self.greens_needed() if self.green_only else o.green_stars.value
            if self.medal_exists(internal):
                entry["medal_forms"] = [f for f in MEDAL_FORMS.get(internal, []) if f in self.locked_forms]
            if self.comet_vanilla:
                # the game's own medals: the comet of a galaxy opens when the medal of this galaxy is taken (not for the Grandmaster comet)
                if internal != GRANDMASTER:
                    entry["comet_saved"] = [n for n in range(1, count + 1) if KINDS.get(internal, {}).get(str(n), {}).get("comet")]
            comets = [n for n in range(1, count + 1) if self.medals and KINDS.get(internal, {}).get(str(n), {}).get("comet")]
            if internal == GRANDMASTER:
                entry["comet"] = {str(n): COMET_COUNT for n in comets}  # the Grandmaster comet asks for all the medals
            else:
                entry["comet_own"] = comets  # a comet star asks for the Comet Medal of its galaxy
            entry["absent"] = [n for n in range(1, count + 1) if not self.star_exists(internal, n)]
            entry["before"] = [self.galaxy_slots[x] for x in self.before_slots(place[internal]) if x in self.galaxy_slots] if internal != GRANDMASTER else []
            forms = {str(n): [f for f in forms_for(internal, n) if f in self.locked_forms] for n in range(1, count + 1)}
            entry["forms"] = {n: names for n, names in forms.items() if names}
            galaxies[internal] = entry
        worlds = {
            str(w): {
                "key": KEY_NAMES.get(w) if keys_mode and w != self.first_world else None,
                "stars": 0 if keys_mode or w == self.first_world else self.star_needs[w],
                "boss": None if keys_mode or w == self.first_world else self.boss_galaxy_before(w),
            }
            for w in range(1, 8)
        }
        return {"galaxies": galaxies, "worlds": worlds}

    def fill_slot_data(self) -> Dict[str, Any]:
        o = self.options
        goal_stage, goal_scenario = self.goal_star()
        greens = [location_code(i, n) for i, g in enumerate(GALAXIES) for n in range(1, SCENARIOS.get(g["internal"], 0) + 1) if (g["internal"], n) in self.green_chosen]
        return {
            "seed": self.multiworld.seed_name,
            "green_goal": o.green_goal.current_key if self.green_only else "",
            "stars_with_green": self.green_only,  # the barriers and the worlds count the Power Stars and the Green Stars together
            "goal_green_total": self.greens_needed() if (self.green_only and not goal_stage) else 0,
            "green_locations": greens if self.green_in_game else [],
            "green_select": self.green_in_game,
            # with the Green Stars alone the Power Stars count as taken: the game's save gets them
            "stars_done": {g["internal"]: [n for n in range(1, SCENARIOS.get(g["internal"], 0) + 1) if KINDS.get(g["internal"], {}).get(str(n), {}).get("type") != "Green" and not self.star_exists(g["internal"], n)] for g in GALAXIES if SCENARIOS.get(g["internal"], 0)} if self.green_only else {},
            "scenarios": {g["internal"]: SCENARIOS[g["internal"]] for g in GALAXIES if SCENARIOS.get(g["internal"])},
            "goal": "bowser" if o.goal == Goal.option_bowser else ("all_stars" if self.all_stars else "green_stars"),
            "goal_stage": goal_stage,
            "goal_scenario": goal_scenario,
            "galaxy_slots": self.galaxy_slots,
            "world_unlock": o.world_unlock.current_key,
            "starting_world": self.first_world,
            "world_star_requirements": [self.star_needs[w] for w in range(1, 8)] if o.world_unlock == WorldUnlock.option_stars else [0] * 7,
            "star_requirements": o.star_requirements.current_key,
            "star_gates": self.gate_needs,
            "star_gates_mode": "linear",
            "hungry_lumas": self.luma_needs,
            "hungry_lumas_mode": o.hungry_lumas.current_key,
            # always: a new save starts on the ship without the intro, and Luigi's door is open
            "skip_intro": True,
            "open_luigi_door": True,
            "unlock_transformations": list(self.locked_forms),
            "comet_medals": self.medals,
            "comet_vanilla": self.comet_vanilla,
            "medals_given": self.medals_given,
            "shop_prices": self.shop_prices(),
            "tracker": self.tracker_data(),
            "music": self.music,
            "skies": self.skies,
            "shuffle_music": bool(o.shuffle_music),
            "shuffle_skyboxes": bool(o.shuffle_skyboxes),
            "mario_color": self.outfits["mario"],
            "luigi_color": self.outfits["luigi"],
            "verified_data": bool(DATA.get("verified")),
        }
