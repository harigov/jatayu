// Jatayu's real Android keyboard, by itself: its sources and resources are
// compiled from the crate where they live, never copied. What is the rig's own
// is the screen the keyboard is up over (src/main) and nothing else; the
// computer it talks to is played by ../../keyboard.mjs.
import org.jetbrains.kotlin.gradle.tasks.KotlinCompile

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

val crate = rootDir.resolve("../../../../crates").canonicalFile
val phone = crate.resolve("jatayu-phone/android/src/main")

android {
    // The keyboard's own package: its code names R without an import.
    namespace = "app.jatayu.phone"
    compileSdk = 36
    defaultConfig {
        applicationId = "app.jatayu.rig"
        minSdk = 31
        targetSdk = 36
        versionCode = 1
        versionName = "1.0"
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_1_8
        targetCompatibility = JavaVersion.VERSION_1_8
    }
    kotlinOptions { jvmTarget = "1.8" }
    lint { checkReleaseBuilds = false }
    sourceSets["main"].java.srcDir(phone.resolve("java"))
    sourceSets["main"].res.srcDir(phone.resolve("res"))
    sourceSets["main"].res.srcDir(layout.buildDirectory.dir("icon"))
}

// Of the crate's sources, the keyboard's.
tasks.withType<KotlinCompile>().configureEach {
    exclude { it.file.startsWith(phone) && it.file.isFile && !it.name.contains("Keyboard") }
}

// The app's own icon, for the phone's settings, where the keyboard is turned on.
val icon by tasks.registering(Sync::class) {
    from(crate.resolve("jatayu-app/gen/android/app/src/main/res")) { include("mipmap-*/ic_launcher*") }
    into(layout.buildDirectory.dir("icon"))
}
tasks.named("preBuild") { dependsOn(icon) }

dependencies {
    // What the keyboard is built with in jatayu-phone/android/build.gradle.kts.
    implementation("androidx.core:core-ktx:1.13.1")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.7.3")
    implementation("com.squareup.okhttp3:okhttp:4.12.0")
    // As the app's build settles them, so that Gradle has them already.
    implementation("androidx.lifecycle:lifecycle-runtime:2.10.0")
    implementation("androidx.profileinstaller:profileinstaller:1.4.0")
    implementation("androidx.collection:collection:1.4.2")
}
