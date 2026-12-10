# What the native core reaches by name: the lister a scan asks for a catalog's pages.
# Its native methods are kept by the app's rule for every class that has some.
-keep class nl.mattix.alpaca.core.shared.Lister { *; }
-keepclassmembers class * implements nl.mattix.alpaca.core.shared.Lister {
    byte[] page(java.lang.String, int);
}
-keep class nl.mattix.alpaca.core.shared.SignInSteps { *; }
-keepclassmembers class * implements nl.mattix.alpaca.core.shared.SignInSteps {
    void onStep(int, java.lang.String);
}
