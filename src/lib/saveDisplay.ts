import { t } from "./i18n.svelte";

const RACE_LABELS: Record<string, string> = {
  NordRace: "诺德人",
  DarkElfRace: "暗精灵",
  HighElfRace: "高精灵",
  WoodElfRace: "木精灵",
  BretonRace: "布莱顿人",
  RedguardRace: "红卫人",
  ArgonianRace: "亚龙人",
  KhajiitRace: "虎人",
  OrcRace: "兽人",
  ImperialRace: "帝国人"
};

export function raceLabel(race: string): string {
  if (!race) return "—";
  const vampire = /Vampire$/i.test(race);
  const key = RACE_LABELS[race.replace(/Vampire$/i, "")];
  if (!key) return race;
  return vampire ? `${t(key)} · ${t("吸血鬼")}` : t(key);
}

export function sexLabel(sex: number): string {
  if (sex === 0) return t("男");
  if (sex === 1) return t("女");
  return "—";
}
