/**
 * Which component draws each Settings page.
 *
 * Every page is a component that takes no props and fills the page. What each
 * is called and which tabs it has are `settings-map.ts`'s; whether it is
 * offered here is `settings-shown.ts`'s.
 */
import type { Component } from 'svelte'
import type { SettingsTab } from './settings-map'
import AccountsPanel from '../../components/settings/pages/AccountsPanel.svelte'
import AgentPanel from '../../components/settings/pages/AgentPanel.svelte'
import AiFeaturesPanel from '../../components/settings/pages/AiFeaturesPanel.svelte'
import AppearancePanel from '../../components/settings/pages/AppearancePanel.svelte'
import BackupPanel from '../../components/settings/pages/BackupPanel.svelte'
import BriefSettingsPanel from '../../components/settings/pages/BriefSettingsPanel.svelte'
import ConnectionsPanel from '../../components/settings/pages/ConnectionsPanel.svelte'
import DataPanel from '../../components/settings/pages/DataPanel.svelte'
import DevicesPanel from '../../components/settings/pages/DevicesPanel.svelte'
import FeedSettingsPanel from '../../components/settings/pages/FeedSettingsPanel.svelte'
import FilesSettingsPanel from '../../components/settings/pages/FilesSettingsPanel.svelte'
import GeneralPanel from '../../components/settings/pages/GeneralPanel.svelte'
import HealthSettingsPanel from '../../components/settings/pages/HealthSettingsPanel.svelte'
import KeepInTouchPanel from '../../components/settings/pages/KeepInTouchPanel.svelte'
import KeysPanel from '../../components/settings/pages/KeysPanel.svelte'
import MailSortingPanel from '../../components/settings/pages/MailSortingPanel.svelte'
import MailWritingPanel from '../../components/settings/pages/MailWritingPanel.svelte'
import MeetingsPanel from '../../components/settings/pages/MeetingsPanel.svelte'
import MemoryPanel from '../../components/settings/pages/MemoryPanel.svelte'
import ModelsPanel from '../../components/settings/pages/ModelsPanel.svelte'
import MoneySettingsPanel from '../../components/settings/pages/MoneySettingsPanel.svelte'
import NoticesPanel from '../../components/settings/pages/NoticesPanel.svelte'
import ProfilePanel from '../../components/settings/pages/ProfilePanel.svelte'
import RecentlyDeleted from '../../components/shell/RecentlyDeleted.svelte'
import RoutinesPanel from '../../components/settings/pages/RoutinesPanel.svelte'
import ScreenTimeSettingsPanel from '../../components/settings/pages/ScreenTimeSettingsPanel.svelte'
import SecurityPanel from '../../components/settings/pages/SecurityPanel.svelte'
import ServerPanel from '../../components/admin/ServerPanel.svelte'
import SkillsPanel from '../../components/settings/pages/SkillsPanel.svelte'
import TemplatesPanel from '../../components/settings/pages/TemplatesPanel.svelte'
import WebSearchPanel from '../../components/settings/pages/WebSearchPanel.svelte'

/** The pages Settings draws itself: all but Activity, which is a view of its
 *  own (`views.svelte.ts`). */
export type SettingsPageTab = Exclude<SettingsTab, 'activity'>

export const SETTINGS_COMPONENTS: Record<SettingsPageTab, Component> = {
  general: GeneralPanel,
  appearance: AppearancePanel,
  notices: NoticesPanel,
  keys: KeysPanel,
  profile: ProfilePanel,
  accounts: AccountsPanel,
  models: ModelsPanel,
  web: WebSearchPanel,
  ai: AiFeaturesPanel,
  assistant: AgentPanel,
  memory: MemoryPanel,
  skills: SkillsPanel,
  routines: RoutinesPanel,
  briefs: BriefSettingsPanel,
  connections: ConnectionsPanel,
  sorting: MailSortingPanel,
  writing: MailWritingPanel,
  feed: FeedSettingsPanel,
  money: MoneySettingsPanel,
  screentime: ScreenTimeSettingsPanel,
  files: FilesSettingsPanel,
  health: HealthSettingsPanel,
  meetings: MeetingsPanel,
  keepintouch: KeepInTouchPanel,
  templates: TemplatesPanel,
  vault: SecurityPanel,
  devices: DevicesPanel,
  backup: BackupPanel,
  data: DataPanel,
  trash: RecentlyDeleted,
  server: ServerPanel,
}
