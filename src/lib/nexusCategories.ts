import { i18n } from "./i18n.svelte";

/**
 * 中文界面下的 Nexus 分类名。键是 Nexus 返回的英文分类名（也是筛选时提交的值），
 * 分类列表本身是固定的，随 Nexus 分类体系维护即可。
 */
const CATEGORY_ZH: Record<string, string> = {
  Armour: "护甲",
  "Followers & Companions": "随从与同伴",
  Patches: "补丁",
  "Body, Face, and Hair": "身体、面部与头发",
  "Models and Textures": "模型与贴图",
  Immersion: "沉浸",
  Gameplay: "玩法",
  "User Interface": "用户界面",
  Weapons: "武器",
  NPC: "NPC",
  "Clothing and Accessories": "服饰与配饰",
  "Quests and Adventures": "任务与冒险",
  "Creatures and Mounts": "生物与坐骑",
  "Magic - Spells & Enchantments": "魔法 - 法术与附魔",
  "Player homes": "玩家住宅",
  Miscellaneous: "杂项",
  Audio: "音频",
  Animation: "动画",
  "Bug Fixes": "错误修复",
  Utilities: "实用工具",
  "Cities, Towns, Villages, and Hamlets": "城市、城镇与村庄",
  "Visuals and Graphics": "画面与图形",
  Overhauls: "大修",
  Environmental: "环境",
  "Weapons and Armour": "武器与护甲",
  Alchemy: "炼金术",
  "Modders Resources": "Mod 作者资源",
  Combat: "战斗",
  "Locations - Vanilla": "地点 - 原版",
  Buildings: "建筑",
  "Locations -  New": "地点 - 新增",
  "Races, Classes, and Birthsigns": "种族、职业与星座",
  Crafting: "制作",
  "Magic - Gameplay": "魔法 - 玩法",
  "Cheats and God items": "作弊与神级物品",
  "Items and Objects - World": "物品与物件 - 世界",
  "Presets - ENB and ReShade": "预设 - ENB 与 ReShade",
  "Skills and Leveling": "技能与升级",
  Dungeons: "地下城",
  "Guilds/Factions": "公会/派系",
  "Followers & Companions - Creatures": "随从与同伴 - 生物",
  VR: "VR",
  "Items and Objects - Player": "物品与物件 - 玩家",
  "Collectables, Treasure Hunts, and Puzzles": "收集品、寻宝与解谜",
  "Armour - Shields": "护甲 - 盾牌",
  Shouts: "龙吼",
  "Save Games": "存档",
  Stealth: "潜行"
};

export function nexusCategoryLabel(name: string): string {
  if (i18n.locale === "zh") return CATEGORY_ZH[name] ?? name;
  return name;
}
