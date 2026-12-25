// The versions the app itself builds with (crates/jatayu-app/gen/android), so
// everything is in Gradle's cache already and nothing is fetched.
buildscript {
    repositories {
        google()
        mavenCentral()
    }
    dependencies {
        classpath("com.android.tools.build:gradle:8.11.0")
        classpath("org.jetbrains.kotlin:kotlin-gradle-plugin:1.9.25")
    }
}

// Nothing built is left in the repository.
val out = File(System.getProperty("user.home"), ".cache/jatayu-lessons/keyboard-rig/build")
allprojects { layout.buildDirectory.set(File(out, if (this == rootProject) "root" else name)) }
