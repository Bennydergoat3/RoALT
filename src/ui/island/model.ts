import type { IconName } from "../Icon";

export type IslandLeaf = {
  id: string;
  icon: IconName;
  label: string;
  shortcut?: string;
  count?: number;
  badge?: number;
  current: boolean;
  alwaysNamed?: boolean;
  onSelect: () => void;
};

export type IslandGroup = {
  id: string;
  icon: IconName;
  label: string;
  children: IslandLeaf[];
  order?: { ids: string[]; onOrder: (ids: string[]) => void };
};

export type IslandModel = {
  label: string;
  main: IslandLeaf[];
  mainOrder: { ids: string[]; onOrder: (ids: string[]) => void };
  groups: IslandGroup[];
  end: IslandLeaf[];
};
