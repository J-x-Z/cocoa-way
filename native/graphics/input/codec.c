/* Aether Core compiler output. */
#include <stdint.h>
#include <stdbool.h>
#include <stddef.h>
typedef struct {} a0_unit;
static int64_t a0_sdiv(int64_t a,int64_t b,unsigned bits,int rem){if(!b)__builtin_trap();int64_t m=bits==64?INT64_MIN:-(INT64_C(1)<<(bits-1));if(a==m&&b==-1)__builtin_trap();return rem?a%b:a/b;}
static uint64_t a0_udiv(uint64_t a,uint64_t b,unsigned bits,int rem){(void)bits;if(!b)__builtin_trap();return rem?a%b:a/b;}
static uint64_t a0_ftou(double x,unsigned bits){if(!(x>0.0))return 0;double lim=bits==64?18446744073709551616.0:(double)(UINT64_C(1)<<bits);if(x>=lim)return bits==64?UINT64_MAX:((UINT64_C(1)<<bits)-1);return (uint64_t)x;}
static int64_t a0_ftos(double x,unsigned bits){if(x!=x)return 0;double lim=bits==64?9223372036854775808.0:(double)(UINT64_C(1)<<(bits-1));int64_t min=bits==64?INT64_MIN:-(INT64_C(1)<<(bits-1));if(x<=-lim)return min;if(x>=lim)return bits==64?INT64_MAX:-min-1;return (int64_t)x;}
static uint32_t a0_f2(uint8_t* a0_v5);
static void a0_f21(uint8_t* a0_v22,uint32_t a0_v23);
static bool a0_f39(uint32_t a0_v40,uint32_t a0_v41,uint32_t a0_v42,uint32_t a0_v43,uint32_t a0_v44,uint32_t a0_v45,uint32_t a0_v46,uint32_t a0_v47);
static uint32_t a0_f126(uint8_t* a0_v127);
uint32_t cw_pad_encode_v1(uint32_t* a0_v141,uint32_t a0_v142,uint8_t* a0_v143,uint32_t a0_v144);
uint32_t cw_pad_decode_v1(uint8_t* a0_v314,uint32_t a0_v315,uint32_t a0_v316,uint32_t* a0_v317);
static uint32_t a0_f2(uint8_t* a0_v5) {
uint8_t* a0_t9 = a0_v5;
int64_t a0_t10 = (int64_t)(0ULL);
void *a0_p11 = (uint8_t*)a0_t9 + (intptr_t)a0_t10 * (intptr_t)sizeof(uint8_t);
uint8_t a0_t11;
__builtin_memcpy(&a0_t11,a0_p11,sizeof(a0_t11));
uint32_t a0_t12 = (uint32_t)a0_t11;
uint8_t* a0_t13 = a0_v5;
int64_t a0_t14 = (int64_t)(1ULL);
void *a0_p15 = (uint8_t*)a0_t13 + (intptr_t)a0_t14 * (intptr_t)sizeof(uint8_t);
uint8_t a0_t15;
__builtin_memcpy(&a0_t15,a0_p15,sizeof(a0_t15));
uint32_t a0_t16 = (uint32_t)a0_t15;
uint32_t a0_t17 = (uint32_t)(8ULL);
uint32_t a0_t18 = (uint32_t)((uint64_t)a0_t16<<((uint64_t)a0_t17 & 31));
uint32_t a0_t19 = a0_t12|a0_t18;
return a0_t19;
}
static void a0_f21(uint8_t* a0_v22,uint32_t a0_v23) {
uint8_t* a0_t25 = a0_v22;
int64_t a0_t26 = (int64_t)(0ULL);
void *a0_p27 = (uint8_t*)a0_t25 + (intptr_t)a0_t26 * (intptr_t)sizeof(uint8_t);
uint32_t a0_t28 = a0_v23;
uint8_t a0_t29 = (uint8_t)a0_t28;
__builtin_memcpy(a0_p27,&a0_t29,sizeof(a0_t29));
uint8_t* a0_t31 = a0_v22;
int64_t a0_t32 = (int64_t)(1ULL);
void *a0_p33 = (uint8_t*)a0_t31 + (intptr_t)a0_t32 * (intptr_t)sizeof(uint8_t);
uint32_t a0_t34 = a0_v23;
uint32_t a0_t35 = (uint32_t)(8ULL);
uint32_t a0_t36 = a0_t34 >> ((uint64_t)a0_t35 & 31);
uint8_t a0_t37 = (uint8_t)a0_t36;
__builtin_memcpy(a0_p33,&a0_t37,sizeof(a0_t37));
}
static bool a0_f39(uint32_t a0_v40,uint32_t a0_v41,uint32_t a0_v42,uint32_t a0_v43,uint32_t a0_v44,uint32_t a0_v45,uint32_t a0_v46,uint32_t a0_v47) {
uint32_t a0_t50 = a0_v40;
uint32_t a0_t51 = (uint32_t)(0ULL);
bool a0_t52 = a0_t50==a0_t51;
if (a0_t52) {
uint32_t a0_t54 = a0_v41;
uint32_t a0_t55 = a0_v42;
uint32_t a0_t56 = a0_t54|a0_t55;
uint32_t a0_t57 = a0_v43;
uint32_t a0_t58 = a0_t56|a0_t57;
uint32_t a0_t59 = a0_v44;
uint32_t a0_t60 = a0_t58|a0_t59;
uint32_t a0_t61 = a0_v45;
uint32_t a0_t62 = a0_t60|a0_t61;
uint32_t a0_t63 = a0_v46;
uint32_t a0_t64 = a0_t62|a0_t63;
uint32_t a0_t65 = a0_v47;
uint32_t a0_t66 = a0_t64|a0_t65;
uint32_t a0_t67 = (uint32_t)(0ULL);
bool a0_t68 = a0_t66==a0_t67;
return a0_t68;
}
uint32_t a0_t71 = a0_v40;
uint32_t a0_t72 = (uint32_t)(1ULL);
bool a0_t73 = a0_t71!=a0_t72;
bool a0_t79 = a0_t73;
if (!a0_t79) {
uint32_t a0_t74 = a0_v41;
uint32_t a0_t75 = (uint32_t)(62463ULL);
uint32_t a0_t76 = a0_t74&a0_t75;
uint32_t a0_t77 = a0_v41;
bool a0_t78 = a0_t76!=a0_t77;
a0_t79 = a0_t78;
}
bool a0_t85 = a0_t79;
if (!a0_t85) {
uint32_t a0_t80 = a0_v41;
uint32_t a0_t81 = (uint32_t)(3ULL);
uint32_t a0_t82 = a0_t80&a0_t81;
uint32_t a0_t83 = (uint32_t)(3ULL);
bool a0_t84 = a0_t82==a0_t83;
a0_t85 = a0_t84;
}
bool a0_t91 = a0_t85;
if (!a0_t91) {
uint32_t a0_t86 = a0_v41;
uint32_t a0_t87 = (uint32_t)(12ULL);
uint32_t a0_t88 = a0_t86&a0_t87;
uint32_t a0_t89 = (uint32_t)(12ULL);
bool a0_t90 = a0_t88==a0_t89;
a0_t91 = a0_t90;
}
bool a0_t97 = a0_t91;
if (!a0_t97) {
uint32_t a0_t92 = a0_v42;
uint32_t a0_t93 = a0_v43;
uint32_t a0_t94 = a0_t92|a0_t93;
uint32_t a0_t95 = (uint32_t)(255ULL);
bool a0_t96 = a0_t94>a0_t95;
a0_t97 = a0_t96;
}
if (a0_t97) {
bool a0_t99 = false;
return a0_t99;
}
uint32_t a0_t102 = a0_v44;
uint32_t a0_t103 = (uint32_t)(32767ULL);
uint32_t a0_t104 = (uint32_t)((uint64_t)a0_t102+(uint64_t)a0_t103);
uint32_t a0_t105 = (uint32_t)(65534ULL);
bool a0_t106 = a0_t104<=a0_t105;
bool a0_t112 = a0_t106;
if (a0_t112) {
uint32_t a0_t107 = a0_v45;
uint32_t a0_t108 = (uint32_t)(32767ULL);
uint32_t a0_t109 = (uint32_t)((uint64_t)a0_t107+(uint64_t)a0_t108);
uint32_t a0_t110 = (uint32_t)(65534ULL);
bool a0_t111 = a0_t109<=a0_t110;
a0_t112 = a0_t111;
}
bool a0_t118 = a0_t112;
if (a0_t118) {
uint32_t a0_t113 = a0_v46;
uint32_t a0_t114 = (uint32_t)(32767ULL);
uint32_t a0_t115 = (uint32_t)((uint64_t)a0_t113+(uint64_t)a0_t114);
uint32_t a0_t116 = (uint32_t)(65534ULL);
bool a0_t117 = a0_t115<=a0_t116;
a0_t118 = a0_t117;
}
bool a0_t124 = a0_t118;
if (a0_t124) {
uint32_t a0_t119 = a0_v47;
uint32_t a0_t120 = (uint32_t)(32767ULL);
uint32_t a0_t121 = (uint32_t)((uint64_t)a0_t119+(uint64_t)a0_t120);
uint32_t a0_t122 = (uint32_t)(65534ULL);
bool a0_t123 = a0_t121<=a0_t122;
a0_t124 = a0_t123;
}
return a0_t124;
}
static uint32_t a0_f126(uint8_t* a0_v127) {
uint8_t* a0_t131 = a0_v127;
uint32_t a0_t130 = a0_f2(a0_t131);
uint32_t a0_v132 = a0_t130;
uint32_t a0_t133 = a0_v132;
uint32_t a0_t134 = (uint32_t)(32768ULL);
uint32_t a0_t135 = a0_t133^a0_t134;
uint32_t a0_t136 = (uint32_t)(32768ULL);
uint32_t a0_t137 = (uint32_t)((uint64_t)a0_t135-(uint64_t)a0_t136);
return a0_t137;
}
uint32_t cw_pad_encode_v1(uint32_t* a0_v141,uint32_t a0_v142,uint8_t* a0_v143,uint32_t a0_v144) {
uint32_t a0_t146 = a0_v144;
uint32_t a0_t147 = (uint32_t)(24ULL);
bool a0_t148 = a0_t146!=a0_t147;
bool a0_t152 = a0_t148;
if (!a0_t152) {
uint32_t a0_t149 = a0_v142;
uint32_t a0_t150 = (uint32_t)(0ULL);
bool a0_t151 = a0_t149==a0_t150;
a0_t152 = a0_t151;
}
bool a0_t158 = a0_t152;
if (!a0_t158) {
uint32_t* a0_t153 = a0_v141;
uint64_t a0_t155 = (uint64_t)(uintptr_t)a0_t153;
uint64_t a0_t156 = (uint64_t)(0ULL);
bool a0_t157 = a0_t155==a0_t156;
a0_t158 = a0_t157;
}
bool a0_t165 = a0_t158;
if (!a0_t165) {
uint32_t* a0_t159 = a0_v141;
uint64_t a0_t160 = (uint64_t)(uintptr_t)a0_t159;
uint64_t a0_t161 = (uint64_t)(3ULL);
uint64_t a0_t162 = a0_t160&a0_t161;
uint64_t a0_t163 = (uint64_t)(0ULL);
bool a0_t164 = a0_t162!=a0_t163;
a0_t165 = a0_t164;
}
bool a0_t170 = a0_t165;
if (!a0_t170) {
uint8_t* a0_t166 = a0_v143;
uint64_t a0_t167 = (uint64_t)(uintptr_t)a0_t166;
uint64_t a0_t168 = (uint64_t)(0ULL);
bool a0_t169 = a0_t167==a0_t168;
a0_t170 = a0_t169;
}
if (a0_t170) {
uint32_t a0_t172 = (uint32_t)(0ULL);
return a0_t172;
}
uint32_t* a0_t177 = a0_v141;
int64_t a0_t178 = (int64_t)(0ULL);
void *a0_p179 = (uint8_t*)a0_t177 + (intptr_t)a0_t178 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t179;
__builtin_memcpy(&a0_t179,a0_p179,sizeof(a0_t179));
uint32_t* a0_t180 = a0_v141;
int64_t a0_t181 = (int64_t)(1ULL);
void *a0_p182 = (uint8_t*)a0_t180 + (intptr_t)a0_t181 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t182;
__builtin_memcpy(&a0_t182,a0_p182,sizeof(a0_t182));
uint32_t* a0_t183 = a0_v141;
int64_t a0_t184 = (int64_t)(2ULL);
void *a0_p185 = (uint8_t*)a0_t183 + (intptr_t)a0_t184 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t185;
__builtin_memcpy(&a0_t185,a0_p185,sizeof(a0_t185));
uint32_t* a0_t186 = a0_v141;
int64_t a0_t187 = (int64_t)(3ULL);
void *a0_p188 = (uint8_t*)a0_t186 + (intptr_t)a0_t187 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t188;
__builtin_memcpy(&a0_t188,a0_p188,sizeof(a0_t188));
uint32_t* a0_t189 = a0_v141;
int64_t a0_t190 = (int64_t)(4ULL);
void *a0_p191 = (uint8_t*)a0_t189 + (intptr_t)a0_t190 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t191;
__builtin_memcpy(&a0_t191,a0_p191,sizeof(a0_t191));
uint32_t* a0_t192 = a0_v141;
int64_t a0_t193 = (int64_t)(5ULL);
void *a0_p194 = (uint8_t*)a0_t192 + (intptr_t)a0_t193 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t194;
__builtin_memcpy(&a0_t194,a0_p194,sizeof(a0_t194));
uint32_t* a0_t195 = a0_v141;
int64_t a0_t196 = (int64_t)(6ULL);
void *a0_p197 = (uint8_t*)a0_t195 + (intptr_t)a0_t196 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t197;
__builtin_memcpy(&a0_t197,a0_p197,sizeof(a0_t197));
uint32_t* a0_t198 = a0_v141;
int64_t a0_t199 = (int64_t)(7ULL);
void *a0_p200 = (uint8_t*)a0_t198 + (intptr_t)a0_t199 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t200;
__builtin_memcpy(&a0_t200,a0_p200,sizeof(a0_t200));
bool a0_t176 = a0_f39(a0_t179,a0_t182,a0_t185,a0_t188,a0_t191,a0_t194,a0_t197,a0_t200);
bool a0_t201 = !a0_t176;
if (a0_t201) {
uint32_t a0_t203 = (uint32_t)(0ULL);
return a0_t203;
}
uint8_t* a0_t208 = a0_v143;
uint32_t a0_t209 = (uint32_t)(22339ULL);
a0_f21(a0_t208,a0_t209);
a0_unit a0_t207 = {};
uint8_t* a0_t213 = a0_v143;
int64_t a0_t214 = (int64_t)(2ULL);
uint8_t* a0_t215 = a0_t213+a0_t214;
uint32_t a0_t216 = (uint32_t)(12624ULL);
a0_f21(a0_t215,a0_t216);
a0_unit a0_t212 = {};
uint8_t* a0_t220 = a0_v143;
int64_t a0_t221 = (int64_t)(4ULL);
uint8_t* a0_t222 = a0_t220+a0_t221;
uint32_t a0_t223 = a0_v142;
a0_f21(a0_t222,a0_t223);
a0_unit a0_t219 = {};
uint8_t* a0_t227 = a0_v143;
int64_t a0_t228 = (int64_t)(6ULL);
uint8_t* a0_t229 = a0_t227+a0_t228;
uint32_t a0_t230 = a0_v142;
uint32_t a0_t231 = (uint32_t)(16ULL);
uint32_t a0_t232 = a0_t230 >> ((uint64_t)a0_t231 & 31);
a0_f21(a0_t229,a0_t232);
a0_unit a0_t226 = {};
uint8_t* a0_t236 = a0_v143;
int64_t a0_t237 = (int64_t)(8ULL);
uint8_t* a0_t238 = a0_t236+a0_t237;
uint32_t* a0_t239 = a0_v141;
int64_t a0_t240 = (int64_t)(1ULL);
void *a0_p241 = (uint8_t*)a0_t239 + (intptr_t)a0_t240 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t241;
__builtin_memcpy(&a0_t241,a0_p241,sizeof(a0_t241));
a0_f21(a0_t238,a0_t241);
a0_unit a0_t235 = {};
uint8_t* a0_t243 = a0_v143;
int64_t a0_t244 = (int64_t)(10ULL);
void *a0_p245 = (uint8_t*)a0_t243 + (intptr_t)a0_t244 * (intptr_t)sizeof(uint8_t);
uint32_t* a0_t246 = a0_v141;
int64_t a0_t247 = (int64_t)(2ULL);
void *a0_p248 = (uint8_t*)a0_t246 + (intptr_t)a0_t247 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t248;
__builtin_memcpy(&a0_t248,a0_p248,sizeof(a0_t248));
uint8_t a0_t249 = (uint8_t)a0_t248;
__builtin_memcpy(a0_p245,&a0_t249,sizeof(a0_t249));
uint8_t* a0_t251 = a0_v143;
int64_t a0_t252 = (int64_t)(11ULL);
void *a0_p253 = (uint8_t*)a0_t251 + (intptr_t)a0_t252 * (intptr_t)sizeof(uint8_t);
uint32_t* a0_t254 = a0_v141;
int64_t a0_t255 = (int64_t)(3ULL);
void *a0_p256 = (uint8_t*)a0_t254 + (intptr_t)a0_t255 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t256;
__builtin_memcpy(&a0_t256,a0_p256,sizeof(a0_t256));
uint8_t a0_t257 = (uint8_t)a0_t256;
__builtin_memcpy(a0_p253,&a0_t257,sizeof(a0_t257));
uint8_t* a0_t261 = a0_v143;
int64_t a0_t262 = (int64_t)(12ULL);
uint8_t* a0_t263 = a0_t261+a0_t262;
uint32_t* a0_t264 = a0_v141;
int64_t a0_t265 = (int64_t)(4ULL);
void *a0_p266 = (uint8_t*)a0_t264 + (intptr_t)a0_t265 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t266;
__builtin_memcpy(&a0_t266,a0_p266,sizeof(a0_t266));
a0_f21(a0_t263,a0_t266);
a0_unit a0_t260 = {};
uint8_t* a0_t270 = a0_v143;
int64_t a0_t271 = (int64_t)(14ULL);
uint8_t* a0_t272 = a0_t270+a0_t271;
uint32_t* a0_t273 = a0_v141;
int64_t a0_t274 = (int64_t)(5ULL);
void *a0_p275 = (uint8_t*)a0_t273 + (intptr_t)a0_t274 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t275;
__builtin_memcpy(&a0_t275,a0_p275,sizeof(a0_t275));
a0_f21(a0_t272,a0_t275);
a0_unit a0_t269 = {};
uint8_t* a0_t279 = a0_v143;
int64_t a0_t280 = (int64_t)(16ULL);
uint8_t* a0_t281 = a0_t279+a0_t280;
uint32_t* a0_t282 = a0_v141;
int64_t a0_t283 = (int64_t)(6ULL);
void *a0_p284 = (uint8_t*)a0_t282 + (intptr_t)a0_t283 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t284;
__builtin_memcpy(&a0_t284,a0_p284,sizeof(a0_t284));
a0_f21(a0_t281,a0_t284);
a0_unit a0_t278 = {};
uint8_t* a0_t288 = a0_v143;
int64_t a0_t289 = (int64_t)(18ULL);
uint8_t* a0_t290 = a0_t288+a0_t289;
uint32_t* a0_t291 = a0_v141;
int64_t a0_t292 = (int64_t)(7ULL);
void *a0_p293 = (uint8_t*)a0_t291 + (intptr_t)a0_t292 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t293;
__builtin_memcpy(&a0_t293,a0_p293,sizeof(a0_t293));
a0_f21(a0_t290,a0_t293);
a0_unit a0_t287 = {};
uint8_t* a0_t297 = a0_v143;
int64_t a0_t298 = (int64_t)(20ULL);
uint8_t* a0_t299 = a0_t297+a0_t298;
uint32_t* a0_t300 = a0_v141;
int64_t a0_t301 = (int64_t)(0ULL);
void *a0_p302 = (uint8_t*)a0_t300 + (intptr_t)a0_t301 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t302;
__builtin_memcpy(&a0_t302,a0_p302,sizeof(a0_t302));
a0_f21(a0_t299,a0_t302);
a0_unit a0_t296 = {};
uint8_t* a0_t306 = a0_v143;
int64_t a0_t307 = (int64_t)(22ULL);
uint8_t* a0_t308 = a0_t306+a0_t307;
uint32_t a0_t309 = (uint32_t)(0ULL);
a0_f21(a0_t308,a0_t309);
a0_unit a0_t305 = {};
uint32_t a0_t311 = (uint32_t)(1ULL);
return a0_t311;
}
uint32_t cw_pad_decode_v1(uint8_t* a0_v314,uint32_t a0_v315,uint32_t a0_v316,uint32_t* a0_v317) {
uint32_t a0_t319 = a0_v315;
uint32_t a0_t320 = (uint32_t)(24ULL);
bool a0_t321 = a0_t319!=a0_t320;
bool a0_t325 = a0_t321;
if (!a0_t325) {
uint32_t a0_t322 = a0_v316;
uint32_t a0_t323 = (uint32_t)(0ULL);
bool a0_t324 = a0_t322==a0_t323;
a0_t325 = a0_t324;
}
bool a0_t330 = a0_t325;
if (!a0_t330) {
uint32_t* a0_t326 = a0_v317;
uint64_t a0_t327 = (uint64_t)(uintptr_t)a0_t326;
uint64_t a0_t328 = (uint64_t)(0ULL);
bool a0_t329 = a0_t327==a0_t328;
a0_t330 = a0_t329;
}
bool a0_t337 = a0_t330;
if (!a0_t337) {
uint32_t* a0_t331 = a0_v317;
uint64_t a0_t332 = (uint64_t)(uintptr_t)a0_t331;
uint64_t a0_t333 = (uint64_t)(3ULL);
uint64_t a0_t334 = a0_t332&a0_t333;
uint64_t a0_t335 = (uint64_t)(0ULL);
bool a0_t336 = a0_t334!=a0_t335;
a0_t337 = a0_t336;
}
bool a0_t342 = a0_t337;
if (!a0_t342) {
uint8_t* a0_t338 = a0_v314;
uint64_t a0_t339 = (uint64_t)(uintptr_t)a0_t338;
uint64_t a0_t340 = (uint64_t)(0ULL);
bool a0_t341 = a0_t339==a0_t340;
a0_t342 = a0_t341;
}
if (a0_t342) {
uint32_t a0_t344 = (uint32_t)(0ULL);
return a0_t344;
}
uint8_t* a0_t349 = a0_v314;
uint32_t a0_t348 = a0_f2(a0_t349);
uint32_t a0_t350 = (uint32_t)(22339ULL);
bool a0_t351 = a0_t348!=a0_t350;
bool a0_t359 = a0_t351;
if (!a0_t359) {
uint8_t* a0_t354 = a0_v314;
int64_t a0_t355 = (int64_t)(2ULL);
uint8_t* a0_t356 = a0_t354+a0_t355;
uint32_t a0_t353 = a0_f2(a0_t356);
uint32_t a0_t357 = (uint32_t)(12624ULL);
bool a0_t358 = a0_t353!=a0_t357;
a0_t359 = a0_t358;
}
bool a0_t375 = a0_t359;
if (!a0_t375) {
uint8_t* a0_t362 = a0_v314;
int64_t a0_t363 = (int64_t)(4ULL);
uint8_t* a0_t364 = a0_t362+a0_t363;
uint32_t a0_t361 = a0_f2(a0_t364);
uint8_t* a0_t367 = a0_v314;
int64_t a0_t368 = (int64_t)(6ULL);
uint8_t* a0_t369 = a0_t367+a0_t368;
uint32_t a0_t366 = a0_f2(a0_t369);
uint32_t a0_t370 = (uint32_t)(16ULL);
uint32_t a0_t371 = (uint32_t)((uint64_t)a0_t366<<((uint64_t)a0_t370 & 31));
uint32_t a0_t372 = a0_t361|a0_t371;
uint32_t a0_t373 = a0_v316;
bool a0_t374 = a0_t372!=a0_t373;
a0_t375 = a0_t374;
}
bool a0_t383 = a0_t375;
if (!a0_t383) {
uint8_t* a0_t378 = a0_v314;
int64_t a0_t379 = (int64_t)(22ULL);
uint8_t* a0_t380 = a0_t378+a0_t379;
uint32_t a0_t377 = a0_f2(a0_t380);
uint32_t a0_t381 = (uint32_t)(0ULL);
bool a0_t382 = a0_t377!=a0_t381;
a0_t383 = a0_t382;
}
if (a0_t383) {
uint32_t a0_t385 = (uint32_t)(0ULL);
return a0_t385;
}
uint8_t* a0_t390 = a0_v314;
int64_t a0_t391 = (int64_t)(20ULL);
uint8_t* a0_t392 = a0_t390+a0_t391;
uint32_t a0_t389 = a0_f2(a0_t392);
uint32_t a0_v393 = a0_t389;
uint8_t* a0_t396 = a0_v314;
int64_t a0_t397 = (int64_t)(8ULL);
uint8_t* a0_t398 = a0_t396+a0_t397;
uint32_t a0_t395 = a0_f2(a0_t398);
uint32_t a0_v399 = a0_t395;
uint8_t* a0_t400 = a0_v314;
int64_t a0_t401 = (int64_t)(10ULL);
void *a0_p402 = (uint8_t*)a0_t400 + (intptr_t)a0_t401 * (intptr_t)sizeof(uint8_t);
uint8_t a0_t402;
__builtin_memcpy(&a0_t402,a0_p402,sizeof(a0_t402));
uint32_t a0_t403 = (uint32_t)a0_t402;
uint32_t a0_v404 = a0_t403;
uint8_t* a0_t405 = a0_v314;
int64_t a0_t406 = (int64_t)(11ULL);
void *a0_p407 = (uint8_t*)a0_t405 + (intptr_t)a0_t406 * (intptr_t)sizeof(uint8_t);
uint8_t a0_t407;
__builtin_memcpy(&a0_t407,a0_p407,sizeof(a0_t407));
uint32_t a0_t408 = (uint32_t)a0_t407;
uint32_t a0_v409 = a0_t408;
uint8_t* a0_t412 = a0_v314;
int64_t a0_t413 = (int64_t)(12ULL);
uint8_t* a0_t414 = a0_t412+a0_t413;
uint32_t a0_t411 = a0_f126(a0_t414);
uint32_t a0_v415 = a0_t411;
uint8_t* a0_t418 = a0_v314;
int64_t a0_t419 = (int64_t)(14ULL);
uint8_t* a0_t420 = a0_t418+a0_t419;
uint32_t a0_t417 = a0_f126(a0_t420);
uint32_t a0_v421 = a0_t417;
uint8_t* a0_t424 = a0_v314;
int64_t a0_t425 = (int64_t)(16ULL);
uint8_t* a0_t426 = a0_t424+a0_t425;
uint32_t a0_t423 = a0_f126(a0_t426);
uint32_t a0_v427 = a0_t423;
uint8_t* a0_t430 = a0_v314;
int64_t a0_t431 = (int64_t)(18ULL);
uint8_t* a0_t432 = a0_t430+a0_t431;
uint32_t a0_t429 = a0_f126(a0_t432);
uint32_t a0_v433 = a0_t429;
uint32_t a0_t436 = a0_v393;
uint32_t a0_t437 = a0_v399;
uint32_t a0_t438 = a0_v404;
uint32_t a0_t439 = a0_v409;
uint32_t a0_t440 = a0_v415;
uint32_t a0_t441 = a0_v421;
uint32_t a0_t442 = a0_v427;
uint32_t a0_t443 = a0_v433;
bool a0_t435 = a0_f39(a0_t436,a0_t437,a0_t438,a0_t439,a0_t440,a0_t441,a0_t442,a0_t443);
bool a0_t444 = !a0_t435;
if (a0_t444) {
uint32_t a0_t446 = (uint32_t)(0ULL);
return a0_t446;
}
uint32_t* a0_t449 = a0_v317;
int64_t a0_t450 = (int64_t)(0ULL);
void *a0_p451 = (uint8_t*)a0_t449 + (intptr_t)a0_t450 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t452 = a0_v393;
__builtin_memcpy(a0_p451,&a0_t452,sizeof(a0_t452));
uint32_t* a0_t454 = a0_v317;
int64_t a0_t455 = (int64_t)(1ULL);
void *a0_p456 = (uint8_t*)a0_t454 + (intptr_t)a0_t455 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t457 = a0_v399;
__builtin_memcpy(a0_p456,&a0_t457,sizeof(a0_t457));
uint32_t* a0_t459 = a0_v317;
int64_t a0_t460 = (int64_t)(2ULL);
void *a0_p461 = (uint8_t*)a0_t459 + (intptr_t)a0_t460 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t462 = a0_v404;
__builtin_memcpy(a0_p461,&a0_t462,sizeof(a0_t462));
uint32_t* a0_t464 = a0_v317;
int64_t a0_t465 = (int64_t)(3ULL);
void *a0_p466 = (uint8_t*)a0_t464 + (intptr_t)a0_t465 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t467 = a0_v409;
__builtin_memcpy(a0_p466,&a0_t467,sizeof(a0_t467));
uint32_t* a0_t469 = a0_v317;
int64_t a0_t470 = (int64_t)(4ULL);
void *a0_p471 = (uint8_t*)a0_t469 + (intptr_t)a0_t470 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t472 = a0_v415;
__builtin_memcpy(a0_p471,&a0_t472,sizeof(a0_t472));
uint32_t* a0_t474 = a0_v317;
int64_t a0_t475 = (int64_t)(5ULL);
void *a0_p476 = (uint8_t*)a0_t474 + (intptr_t)a0_t475 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t477 = a0_v421;
__builtin_memcpy(a0_p476,&a0_t477,sizeof(a0_t477));
uint32_t* a0_t479 = a0_v317;
int64_t a0_t480 = (int64_t)(6ULL);
void *a0_p481 = (uint8_t*)a0_t479 + (intptr_t)a0_t480 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t482 = a0_v427;
__builtin_memcpy(a0_p481,&a0_t482,sizeof(a0_t482));
uint32_t* a0_t484 = a0_v317;
int64_t a0_t485 = (int64_t)(7ULL);
void *a0_p486 = (uint8_t*)a0_t484 + (intptr_t)a0_t485 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t487 = a0_v433;
__builtin_memcpy(a0_p486,&a0_t487,sizeof(a0_t487));
uint32_t a0_t489 = (uint32_t)(1ULL);
return a0_t489;
}
