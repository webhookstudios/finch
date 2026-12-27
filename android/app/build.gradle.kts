import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
    id("org.jetbrains.kotlin.plugin.serialization")
}

android {
    lint {
        // media3 marks much of what a car needs as open to change; its version is pinned here.
        disable += "UnsafeOptInUsageError"
    }
    namespace = "io.github.webhookstudios.finch"
    compileSdk = 36
    buildToolsVersion = "36.0.0"

    defaultConfig {
        applicationId = "io.github.webhookstudios.finch"
        minSdk = 26
        targetSdk = 36
        versionCode = 100
        versionName = "1.0.0"
        testInstrumentationRunner = "io.github.webhookstudios.finch.TestRunner"
        ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
    }
    // The key every published version is signed with. It stays outside the project: see the README.
    val key = file(System.getenv("ANDROID_RELEASE_KEY") ?: "${System.getProperty("user.home")}/.config/webhookstudios/android-release.properties")
    if (key.exists()) signingConfigs.create("release") {
        val p = Properties().apply { key.inputStream().use(::load) }
        storeFile = file(p.getProperty("storeFile"))
        storePassword = p.getProperty("storePassword")
        keyAlias = p.getProperty("keyAlias")
        keyPassword = p.getProperty("keyPassword")
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            // Without the release key (anyone building it for themselves), it's signed for trying out.
            signingConfig = signingConfigs.findByName("release") ?: signingConfigs.getByName("debug")
        }
    }
    buildFeatures { compose = true; buildConfig = true }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    packaging { resources.excludes += "/META-INF/{AL2.0,LGPL2.1}" }
}

kotlin {
    compilerOptions {
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
        optIn.addAll(
            "androidx.media3.common.util.UnstableApi",
            "androidx.compose.material3.ExperimentalMaterial3Api",
            "androidx.compose.foundation.ExperimentalFoundationApi",
            "androidx.compose.foundation.layout.ExperimentalLayoutApi",
            "kotlinx.coroutines.ExperimentalCoroutinesApi",
            "androidx.compose.ui.text.ExperimentalTextApi",
        )
    }
}

// Finch's shared Rust code, built for phones and the emulator before the app is put together.
val rust = tasks.register<Exec>("rust") {
    workingDir = rootDir
    commandLine("sh", "rust/build.sh")
    inputs.files(
        fileTree("$rootDir/rust") { include("src/**", "Cargo.*", "build.sh") },
        fileTree("$rootDir/../crates/finch-core") { include("src/**", "Cargo.toml") },
        file("$rootDir/../crates/sedge-kit/assets/themes.json"),
    )
    outputs.dir("src/main/jniLibs")
}
tasks.named("preBuild") { dependsOn(rust) }

dependencies {
    val media3 = "1.11.2"
    implementation("androidx.media3:media3-exoplayer:$media3")
    implementation("androidx.media3:media3-exoplayer-hls:$media3")
    implementation("androidx.media3:media3-session:$media3")

    implementation(platform("androidx.compose:compose-bom:2026.06.01"))
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.animation:animation")
    implementation("androidx.compose.material3:material3:1.4.0")
    implementation("androidx.activity:activity-compose:1.13.1")
    implementation("androidx.core:core-ktx:1.18.0")
    implementation("androidx.core:core-splashscreen:1.0.1")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.10.0")
    implementation("androidx.navigation:navigation-compose:2.9.8")
    implementation("androidx.work:work-runtime:2.12.0")

    implementation("io.coil-kt.coil3:coil-compose:3.5.0")
    implementation("io.coil-kt.coil3:coil-network-okhttp:3.5.0")
    implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.11.0")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-guava:1.10.2")

    androidTestImplementation("androidx.test:runner:1.7.0")
    androidTestImplementation("androidx.test.ext:junit:1.3.0")
}
