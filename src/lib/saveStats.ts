import { i18n } from "./i18n.svelte";
import type { SaveMiscStat } from "./types";

const STAT_LABELS_ZH: Record<string, string> = {
  // General
  Mauls: "猛击次数",
  "Werewolf Transformations": "狼人变化次数",
  "Vampirism Cures": "治愈吸血鬼次数",
  "Necks Bitten": "吸血次数",
  "Days as a Werewolf": "狼人天数",
  "Days as a Vampire": "吸血鬼天数",
  "Locations Discovered": "已发现地点",
  "Dungeons Cleared": "已清理地下城",
  "Days Passed": "游戏内天数",
  "Hours Slept": "睡眠小时数",
  "Hours Waiting": "等待小时数",
  "Standing Stones Found": "已发现立石",
  "Gold Found": "获得金币",
  "Most Gold Carried": "最多携带金币",
  "Chests Looted": "搜刮箱子",
  "Skill Increases": "技能提升",
  "Skill Books Read": "已读技能书",
  "Food Eaten": "进食次数",
  "Training Sessions": "训练次数",
  "Books Read": "已读书籍",
  "Horses Owned": "拥有马匹",
  "Houses Owned": "拥有房屋",
  "Stores Invested In": "投资商店",
  Barters: "交易次数",
  Persuasions: "说服次数",
  Bribes: "贿赂次数",
  Intimidations: "威吓次数",
  "Diseases Contracted": "感染疾病",
  // Quest
  "Dragonborn Quests Completed": "龙裔任务完成",
  "Dawnguard Quests Completed": "黎明守卫任务完成",
  "Quests Completed": "已完成任务",
  "Misc Objectives Completed": "已完成杂项目标",
  "Main Quests Completed": "主线任务完成",
  "Side Quests Completed": "支线任务完成",
  "The Companions Quests Completed": "战友团任务完成",
  "College of Winterhold Quests Completed": "冬堡学院任务完成",
  "Thieves' Guild Quests Completed": "盗贼公会任务完成",
  "The Dark Brotherhood Quests Completed": "黑暗兄弟会任务完成",
  "Civil War Quests Completed": "内战任务完成",
  "Daedric Quests Completed": "魔神任务完成",
  "Questlines Completed": "任务线完成",
  // Combat
  "People Killed": "击杀人数",
  "Animals Killed": "击杀动物",
  "Creatures Killed": "击杀生物",
  "Undead Killed": "击杀亡灵",
  "Daedra Killed": "击杀魔族",
  "Automatons Killed": "击杀机械",
  "Favorite Weapon": "最常用武器",
  "Critical Strikes": "暴击次数",
  "Sneak Attacks": "潜行攻击",
  Backstabs: "背刺次数",
  "Weapons Disarmed": "缴械次数",
  "Brawls Won": "斗殴获胜",
  "Bunnies Slaughtered": "击杀兔子",
  // Magic
  "Spells Learned": "已学法术",
  "Favorite Spell": "最常用法术",
  "Favorite School": "最常用法术系",
  "Dragon Souls Collected": "龙魂收集",
  "Words Of Power Learned": "已学力量之语",
  "Words Of Power Unlocked": "已解锁力量之语",
  "Shouts Learned": "已学龙吼",
  "Shouts Unlocked": "已解锁龙吼",
  "Shouts Mastered": "精通龙吼",
  "Times Shouted": "龙吼次数",
  "Favorite Shout": "最常用龙吼",
  // Crafting
  "Soul Gems Used": "使用灵魂石",
  "Souls Trapped": "捕获灵魂",
  "Magic Items Made": "制作魔法物品",
  "Weapons Improved": "强化武器",
  "Weapons Made": "打造武器",
  "Armor Improved": "强化护甲",
  "Armor Made": "打造护甲",
  "Potions Mixed": "调制药水",
  "Potions Used": "使用药水",
  "Poisons Mixed": "调制毒药",
  "Poisons Used": "使用毒药",
  "Ingredients Harvested": "采集材料",
  "Ingredients Eaten": "食用材料",
  "Nirnroots Found": "发现奈恩根",
  "Wings Plucked": "摘取翅膀",
  // Crime
  "Winterhold Bounty": "冬堡赏金",
  "Whiterun Bounty": "雪漫赏金",
  "Tribal Orcs Bounty": "兽人部落赏金",
  "The Rift Bounty": "裂谷赏金",
  "The Reach Bounty": "瑞驰赏金",
  "The Pale Bounty": "晨星赏金",
  "Hjaalmarch Bounty": "亚尔玛奇赏金",
  "Haafingar Bounty": "哈芬加尔赏金",
  "Falkreath Bounty": "佛克瑞斯赏金",
  "Eastmarch Bounty": "东境赏金",
  "Total Lifetime Bounty": "累计赏金",
  "Largest Bounty": "最高赏金",
  "Locks Picked": "开锁次数",
  "Pockets Picked": "扒窃次数",
  "Items Pickpocketed": "偷窃物品数",
  "Times Jailed": "入狱次数",
  "Days Jailed": "入狱天数",
  "Fines Paid": "缴纳罚金",
  "Jail Escapes": "越狱次数",
  "Items Stolen": "盗窃物品数",
  Assaults: "袭击次数",
  Murders: "谋杀次数",
  "Horses Stolen": "偷马次数",
  Trespasses: "非法闯入",
  // DLC
  NumVampirePerks: "吸血鬼专长数",
  NumWerewolfPerks: "狼人专长数",
  "Solstheim Locations Discovered": "索瑟姆已发现地点",
  StalhrimItemsCrafted: "打造斯塔尔里姆物品"
};

const CATEGORY_LABELS: Record<number, [zh: string, en: string]> = {
  0: ["常规", "General"],
  1: ["任务", "Quests"],
  2: ["战斗", "Combat"],
  3: ["魔法", "Magic"],
  4: ["制作", "Crafting"],
  5: ["犯罪", "Crime"],
  6: ["DLC", "DLC"]
};

export const HIGHLIGHT_STAT_NAMES = [
  "Locations Discovered",
  "Quests Completed",
  "Dungeons Cleared",
  "Skill Increases",
  "Books Read",
  "Days Passed",
  "Gold Found",
  "Chests Looted"
];

export function statLabel(name: string): string {
  return i18n.locale === "zh" ? (STAT_LABELS_ZH[name] ?? name) : name;
}

export function miscCategoryLabel(category: number): string {
  const entry = CATEGORY_LABELS[category];
  if (!entry) return String(category);
  return i18n.locale === "zh" ? entry[0] : entry[1];
}

export function statValue(stats: SaveMiscStat[] | null | undefined, name: string): number | null {
  const found = stats?.find((stat) => stat.name === name);
  return found ? found.value : null;
}
