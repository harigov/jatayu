// The household server's own page in a browser: its administration, signed in
// with the server's passphrase. Served by the server at `/`, from the same
// build as the app, and sharing its stylesheets, so it looks like the app.
// It loads none of the application: only the Server page's components.
import '../styles/app.css'
import { markAdminSite } from '../lib/admin/admin-site'
import { bootWindow } from '../lib/shell/window-boot'
import AdminSite from './AdminSite.svelte'

// Before anything is drawn: the store reads this to choose its transport.
markAdminSite()

export default bootWindow('site', AdminSite, { follow: true })
