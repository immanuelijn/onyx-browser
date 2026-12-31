import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

// The signing key stays out of git: key.properties names the keystore and its passwords.
val key = Properties().apply { rootProject.file("key.properties").takeIf { it.exists() }?.inputStream()?.use(::load) }

android {
    namespace = "io.github.immanuelijn.onyx"
    compileSdk { version = release(37) { minorApiLevel = 1 } }
    buildToolsVersion = "37.0.0"
    ndkVersion = "28.2.13676358"
    defaultConfig {
        applicationId = "io.github.immanuelijn.onyx"
        minSdk = 29
        targetSdk = 36 // Google Play's minimum since August 31, 2026
        versionCode = 1
        versionName = "1.0.0"
        ndk { abiFilters += listOf("arm64-v8a", "armeabi-v7a", "x86_64") }
    }
    signingConfigs {
        if (key.isNotEmpty()) create("release") {
            storeFile = rootProject.file(key.getProperty("storeFile"))
            storePassword = key.getProperty("storePassword")
            keyAlias = key.getProperty("keyAlias")
            keyPassword = key.getProperty("keyPassword")
        }
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.findByName("release")
        }
    }
    buildFeatures { compose = true }
    // No dependency list for Google inside the APK: it is encrypted, so nobody else can check it.
    dependenciesInfo { includeInApk = false; includeInBundle = false }
    sourceSets["main"].assets.srcDir("build/lists")
    sourceSets["main"].jniLibs.srcDir("build/core")
}

// Only the lists whose licences allow app stores; the desktop's uBlock lists are GPL-only.
val lists by tasks.registering(Sync::class) {
    from(rootProject.file("../../ui/lists")) { include("easylist.txt", "easyprivacy.txt") }
    from(rootProject.file("../lists"))
    into(layout.projectDirectory.dir("build/lists"))
}

// The Rust core, once per kind of phone processor.
val core = listOf(
    Triple("arm64-v8a", "aarch64-linux-android", "aarch64-linux-android"),
    Triple("armeabi-v7a", "armv7-linux-androideabi", "armv7a-linux-androideabi"),
    Triple("x86_64", "x86_64-linux-android", "x86_64-linux-android"),
).map { (abi, target, clang) ->
    val build = tasks.register<Exec>("cargo-$abi") {
        val bin = androidComponents.sdkComponents.ndkDirectory.get().asFile.resolve("toolchains/llvm/prebuilt").listFiles()!!.first().resolve("bin")
        workingDir = rootProject.file("../core")
        environment("CARGO_TARGET_${target.uppercase().replace('-', '_')}_LINKER", bin.resolve("${clang}29-clang").path)
        environment("CARGO_TARGET_${target.uppercase().replace('-', '_')}_RUSTFLAGS", "-Clink-arg=-Wl,-z,max-page-size=16384") // Google Play: 16 KB pages
        commandLine("cargo", "build", "--release", "--lib", "--target", target)
        inputs.files(rootProject.fileTree("../core/src"), rootProject.file("../core/Cargo.toml"), rootProject.file("../core/Cargo.lock"), rootProject.file("../../src/links.rs"))
        outputs.file(rootProject.file("../core/target/$target/release/libonyxcore.so"))
    }
    tasks.register<Copy>("core-$abi") {
        from(build)
        into(layout.projectDirectory.dir("build/core/$abi"))
    }
}
tasks.named("preBuild") { dependsOn(lists, core) }

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.12.00"))
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.13.1")
    implementation("androidx.webkit:webkit:1.18.0")
}
