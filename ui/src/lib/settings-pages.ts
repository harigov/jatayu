/**
 * Which component draws each Settings page.
 *
 * Every page is a component that takes no props and fills the page. What each
 * is called and which tabs it has are `settings-map.ts`'s; whether it is
 * offered here is `settings-shown.ts`'s.
 */
import type { Component } from 'svelte'
import type { SettingsTab } from './settings-map'
import AccountsPanel from '../components/AccountsPanel.svelte'
import ActivityPanel from '../components/ActivityPanel.svelte'
import AgentPanel from '../components/AgentPanel.svelte'
import AiFeaturesPanel from '../components/AiFeaturesPanel.svelte'
import AppearancePanel from '../components/AppearancePanel.svelte'
import BackupPanel from '../components/BackupPanel.svelte'
import BriefSettingsPanel from '../components/BriefSettingsPanel.svelte'
import ConnectionsPanel from '../components/ConnectionsPanel.svelte'
import DataPanel from '../components/DataPanel.svelte'
import DevicesPanel from '../components/DevicesPanel.svelte'
import FeedSettingsPanel from '../components/FeedSettingsPanel.svelte'
import FilesSettingsPanel from '../components/FilesSettingsPanel.svelte'
import GeneralPanel from '../components/GeneralPanel.svelte'
import HealthSettingsPanel from '../components/HealthSettingsPanel.svelte'
import KeepInTouchPanel from '../components/KeepInTouchPanel.svelte'
import KeysPanel from '../components/KeysPanel.svelte'
import MailSortingPanel from '../components/MailSortingPanel.svelte'
import MailWritingPanel from '../components/MailWritingPanel.svelte'
import MeetingsPanel from '../components/MeetingsPanel.svelte'
import MemoryPanel from '../components/MemoryPanel.svelte'
import ModelsPanel from '../components/ModelsPanel.svelte'
import MoneySettingsPanel from '../components/MoneySettingsPanel.svelte'
import NoticesPanel from '../components/NoticesPanel.svelte'
import ProfilePanel from '../components/ProfilePanel.svelte'
import RecentlyDeleted from '../components/RecentlyDeleted.svelte'
import RoutinesPanel from '../components/RoutinesPanel.svelte'
import ScreenTimeSettingsPanel from '../components/ScreenTimeSettingsPanel.svelte'
import SecurityPanel from '../components/SecurityPanel.svelte'
import ServerPanel from '../components/ServerPanel.svelte'
import SkillsPanel from '../components/SkillsPanel.svelte'
import TemplatesPanel from '../components/TemplatesPanel.svelte'
import WebSearchPanel from '../components/WebSearchPanel.svelte'

export const SETTINGS_COMPONENTS: Record<SettingsTab, Component> = {
  activity: ActivityPanel,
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
