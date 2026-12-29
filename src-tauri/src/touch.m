#import <Foundation/Foundation.h>
#import <LocalAuthentication/LocalAuthentication.h>
#import <Security/Security.h>

// Called only on Tauri's blocking worker threads.
static BOOL available(LAContext *ctx) {
    return [ctx canEvaluatePolicy:LAPolicyDeviceOwnerAuthenticationWithBiometrics error:nil]
        && ctx.biometryType == LABiometryTypeTouchID;
}

static BOOL authenticate(NSString *reason) {
    LAContext *ctx = [LAContext new];
    if (!available(ctx)) return NO;
    ctx.localizedFallbackTitle = @"";
    dispatch_semaphore_t done = dispatch_semaphore_create(0);
    __block BOOL accepted = NO;
    [ctx evaluatePolicy:LAPolicyDeviceOwnerAuthenticationWithBiometrics localizedReason:reason
                  reply:^(BOOL success, NSError *error) {
        (void)error;
        accepted = success;
        dispatch_semaphore_signal(done);
    }];
    dispatch_semaphore_wait(done, DISPATCH_TIME_FOREVER);
    return accepted;
}

static BOOL isCatalog(const char *account) {
    return strcmp(account, "rustam26/AKeenetic") == 0;
}

static NSMutableDictionary *query(const char *account) {
    return [@{(__bridge id)kSecClass: (__bridge id)kSecClassGenericPassword,
              (__bridge id)kSecAttrService: isCatalog(account) ? @"com.akeenetic.desktop.github" : @"com.akeenetic.desktop.router",
              (__bridge id)kSecAttrAccount: [NSString stringWithUTF8String:account]} mutableCopy];
}

bool ak_available(void) {
    @autoreleasepool { return available([LAContext new]); }
}

OSStatus ak_exists(const char *account) {
    @autoreleasepool {
        NSMutableDictionary *q = query(account);
        q[(__bridge id)kSecReturnAttributes] = @YES;
        CFTypeRef attrs = NULL;
        OSStatus status = SecItemCopyMatching((__bridge CFDictionaryRef)q, &attrs);
        if (attrs) CFRelease(attrs);
        return status;
    }
}

OSStatus ak_save(const char *account, const char *password, bool english) {
    @autoreleasepool {
        if (!isCatalog(account) && !authenticate(english ? @"Save the router password for AKeenetic" : @"Сохранить пароль роутера для входа в AKeenetic")) return errSecUserCanceled;
        NSMutableDictionary *q = query(account);
        NSData *data = [NSData dataWithBytes:password length:strlen(password)];
        NSDictionary *values = @{(__bridge id)kSecValueData: data};
        OSStatus status = SecItemUpdate((__bridge CFDictionaryRef)q, (__bridge CFDictionaryRef)values);
        if (status != errSecItemNotFound) return status;
        [q addEntriesFromDictionary:values];
        q[(__bridge id)kSecAttrLabel] = isCatalog(account) ? @"AKeenetic GitHub catalogue" : @"AKeenetic";
        return SecItemAdd((__bridge CFDictionaryRef)q, NULL);
    }
}

OSStatus ak_read(const char *account, char **out, bool english) {
    @autoreleasepool {
        if (!isCatalog(account) && !authenticate(english ? @"Sign in to your router with AKeenetic" : @"Войти в роутер через AKeenetic")) return errSecUserCanceled;
        NSMutableDictionary *q = query(account);
        q[(__bridge id)kSecReturnData] = @YES;
        CFTypeRef value = NULL;
        OSStatus status = SecItemCopyMatching((__bridge CFDictionaryRef)q, &value);
        if (status != errSecSuccess) return status;
        NSData *data = CFBridgingRelease(value);
        if (!data.length || memchr(data.bytes, 0, data.length)) return errSecDecode;
        *out = strndup(data.bytes, data.length);
        return *out ? errSecSuccess : errSecAllocate;
    }
}

OSStatus ak_forget(const char *account) {
    @autoreleasepool {
        return SecItemDelete((__bridge CFDictionaryRef)query(account));
    }
}
