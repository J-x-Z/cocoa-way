/* Aether Core compiler output. */
#include <stdint.h>
#include <stdbool.h>
#include <stddef.h>
typedef struct {} a0_unit;
static int64_t a0_sdiv(int64_t a,int64_t b,unsigned bits,int rem){if(!b)__builtin_trap();int64_t m=bits==64?INT64_MIN:-(INT64_C(1)<<(bits-1));if(a==m&&b==-1)__builtin_trap();return rem?a%b:a/b;}
static uint64_t a0_udiv(uint64_t a,uint64_t b,unsigned bits,int rem){(void)bits;if(!b)__builtin_trap();return rem?a%b:a/b;}
static uint64_t a0_ftou(double x,unsigned bits){if(!(x>0.0))return 0;double lim=bits==64?18446744073709551616.0:(double)(UINT64_C(1)<<bits);if(x>=lim)return bits==64?UINT64_MAX:((UINT64_C(1)<<bits)-1);return (uint64_t)x;}
static int64_t a0_ftos(double x,unsigned bits){if(x!=x)return 0;double lim=bits==64?9223372036854775808.0:(double)(UINT64_C(1)<<(bits-1));int64_t min=bits==64?INT64_MIN:-(INT64_C(1)<<(bits-1));if(x<=-lim)return min;if(x>=lim)return bits==64?INT64_MAX:-min-1;return (int64_t)x;}
typedef struct a0_s433 a0_s433;
typedef struct a0_s2 a0_s2;
struct a0_s433 {
uint64_t a0_m436;
uint64_t a0_m437;
uint64_t a0_m438;
uint64_t a0_m439;
uint64_t a0_m440;
uint64_t a0_m441;
uint64_t a0_m442;
};
struct a0_s2 {
int32_t a0_m5;
int32_t a0_m6;
int32_t a0_m7;
int32_t a0_m8;
};
static int32_t a0_f9(int32_t a0_v10,int32_t a0_v11);
static int32_t a0_f23(int32_t a0_v24,int32_t a0_v25);
static int32_t a0_f36(int32_t a0_v37,int32_t a0_v38,int32_t a0_v39);
static int64_t a0_f66(a0_s2 a0_v67);
static a0_s2 a0_f77(a0_s2 a0_v78,a0_s2 a0_v79);
uint32_t cw_damage_v1(a0_s2* a0_v133,uint32_t a0_v135,int32_t a0_v136,int32_t a0_v137,a0_s2* a0_v138);
void cw_bgra_v1(uint32_t* a0_v320,uint32_t a0_v321,uint32_t a0_v322,uint32_t a0_v323);
static uint32_t a0_f443(a0_s433* a0_v445,uint64_t a0_v446,uint64_t a0_v447);
static uint32_t a0_f479(a0_s433* a0_v480,uint64_t a0_v481,uint64_t a0_v482,uint64_t a0_v483,bool a0_v485);
uint32_t cw_display_budget_v1(a0_s433* a0_v746,uint64_t a0_v747,uint64_t a0_v748,uint64_t a0_v749);
uint32_t cw_shared_budget_v1(a0_s433* a0_v760,uint64_t a0_v761,uint64_t a0_v762,uint64_t a0_v763);
static int32_t a0_f9(int32_t a0_v10,int32_t a0_v11) {
int32_t a0_t14 = a0_v10;
int32_t a0_t15 = a0_v11;
bool a0_t16 = a0_t14<a0_t15;
if (a0_t16) {
int32_t a0_t18 = a0_v10;
return a0_t18;
}
int32_t a0_t21 = a0_v11;
return a0_t21;
}
static int32_t a0_f23(int32_t a0_v24,int32_t a0_v25) {
int32_t a0_t27 = a0_v24;
int32_t a0_t28 = a0_v25;
bool a0_t29 = a0_t27>a0_t28;
if (a0_t29) {
int32_t a0_t31 = a0_v24;
return a0_t31;
}
int32_t a0_t34 = a0_v25;
return a0_t34;
}
static int32_t a0_f36(int32_t a0_v37,int32_t a0_v38,int32_t a0_v39) {
int32_t a0_t42 = a0_v37;
int64_t a0_t43 = (int64_t)a0_t42;
int32_t a0_t44 = a0_v38;
int64_t a0_t45 = (int64_t)a0_t44;
int64_t a0_t46 = (int64_t)((uint64_t)a0_t43+(uint64_t)a0_t45);
int64_t a0_v47 = a0_t46;
int64_t a0_t48 = a0_v47;
int64_t a0_t49 = (int64_t)(0ULL);
bool a0_t50 = a0_t48<=a0_t49;
if (a0_t50) {
int32_t a0_t52 = (int32_t)(0ULL);
return a0_t52;
}
int64_t a0_t55 = a0_v47;
int32_t a0_t56 = a0_v39;
int64_t a0_t57 = (int64_t)a0_t56;
bool a0_t58 = a0_t55>=a0_t57;
if (a0_t58) {
int32_t a0_t60 = a0_v39;
return a0_t60;
}
int64_t a0_t63 = a0_v47;
int32_t a0_t64 = (int32_t)a0_t63;
return a0_t64;
}
static int64_t a0_f66(a0_s2 a0_v67) {
a0_s2 a0_t69 = a0_v67;
int32_t a0_t70 = a0_t69.a0_m7;
int64_t a0_t71 = (int64_t)a0_t70;
a0_s2 a0_t72 = a0_v67;
int32_t a0_t73 = a0_t72.a0_m8;
int64_t a0_t74 = (int64_t)a0_t73;
int64_t a0_t75 = (int64_t)((uint64_t)a0_t71*(uint64_t)a0_t74);
return a0_t75;
}
static a0_s2 a0_f77(a0_s2 a0_v78,a0_s2 a0_v79) {
a0_s2 a0_t83 = a0_v78;
int32_t a0_t84 = a0_t83.a0_m5;
a0_s2 a0_t85 = a0_v79;
int32_t a0_t86 = a0_t85.a0_m5;
int32_t a0_t82 = a0_f9(a0_t84,a0_t86);
int32_t a0_v87 = a0_t82;
a0_s2 a0_t90 = a0_v78;
int32_t a0_t91 = a0_t90.a0_m6;
a0_s2 a0_t92 = a0_v79;
int32_t a0_t93 = a0_t92.a0_m6;
int32_t a0_t89 = a0_f9(a0_t91,a0_t93);
int32_t a0_v94 = a0_t89;
int32_t a0_t97 = a0_v87;
int32_t a0_t99 = a0_v94;
a0_s2 a0_t103 = a0_v78;
int32_t a0_t104 = a0_t103.a0_m5;
a0_s2 a0_t105 = a0_v78;
int32_t a0_t106 = a0_t105.a0_m7;
int32_t a0_t107 = (int32_t)((uint64_t)a0_t104+(uint64_t)a0_t106);
a0_s2 a0_t108 = a0_v79;
int32_t a0_t109 = a0_t108.a0_m5;
a0_s2 a0_t110 = a0_v79;
int32_t a0_t111 = a0_t110.a0_m7;
int32_t a0_t112 = (int32_t)((uint64_t)a0_t109+(uint64_t)a0_t111);
int32_t a0_t102 = a0_f23(a0_t107,a0_t112);
int32_t a0_t113 = a0_v87;
int32_t a0_t114 = (int32_t)((uint64_t)a0_t102-(uint64_t)a0_t113);
a0_s2 a0_t118 = a0_v78;
int32_t a0_t119 = a0_t118.a0_m6;
a0_s2 a0_t120 = a0_v78;
int32_t a0_t121 = a0_t120.a0_m8;
int32_t a0_t122 = (int32_t)((uint64_t)a0_t119+(uint64_t)a0_t121);
a0_s2 a0_t123 = a0_v79;
int32_t a0_t124 = a0_t123.a0_m6;
a0_s2 a0_t125 = a0_v79;
int32_t a0_t126 = a0_t125.a0_m8;
int32_t a0_t127 = (int32_t)((uint64_t)a0_t124+(uint64_t)a0_t126);
int32_t a0_t117 = a0_f23(a0_t122,a0_t127);
int32_t a0_t128 = a0_v94;
int32_t a0_t129 = (int32_t)((uint64_t)a0_t117-(uint64_t)a0_t128);
a0_s2 a0_t95;
a0_t95.a0_m5 = a0_t97;
a0_t95.a0_m6 = a0_t99;
a0_t95.a0_m7 = a0_t114;
a0_t95.a0_m8 = a0_t129;
return a0_t95;
}
uint32_t cw_damage_v1(a0_s2* a0_v133,uint32_t a0_v135,int32_t a0_v136,int32_t a0_v137,a0_s2* a0_v138) {
int32_t a0_t140 = a0_v136;
int32_t a0_t141 = (int32_t)(0ULL);
bool a0_t142 = a0_t140<=a0_t141;
bool a0_t146 = a0_t142;
if (!a0_t146) {
int32_t a0_t143 = a0_v137;
int32_t a0_t144 = (int32_t)(0ULL);
bool a0_t145 = a0_t143<=a0_t144;
a0_t146 = a0_t145;
}
if (a0_t146) {
uint32_t a0_t148 = (uint32_t)(0ULL);
return a0_t148;
}
uint32_t a0_t151 = (uint32_t)(0ULL);
uint32_t a0_v152 = a0_t151;
uint32_t a0_t153 = (uint32_t)(0ULL);
uint32_t a0_v154 = a0_t153;
while (true) {
uint32_t a0_t155 = a0_v154;
uint32_t a0_t156 = a0_v135;
bool a0_t157 = a0_t155<a0_t156;
if (!a0_t157) break;
{
a0_s2* a0_t159 = a0_v133;
uint32_t a0_t160 = a0_v154;
void *a0_p161 = (uint8_t*)a0_t159 + (intptr_t)a0_t160 * (intptr_t)sizeof(a0_s2);
a0_s2 a0_t161;
__builtin_memcpy(&a0_t161,a0_p161,sizeof(a0_t161));
a0_s2 a0_v162 = a0_t161;
void *a0_p163 = (void*)&a0_v154;
uint32_t a0_t163;
__builtin_memcpy(&a0_t163,a0_p163,sizeof(a0_t163));
uint32_t a0_t164 = (uint32_t)(1ULL);
uint32_t a0_t165 = (uint32_t)((uint64_t)a0_t163+(uint64_t)a0_t164);
__builtin_memcpy(a0_p163,&a0_t165,sizeof(a0_t165));
int32_t a0_t168 = (int32_t)(0ULL);
a0_s2 a0_t169 = a0_v162;
int32_t a0_t170 = a0_t169.a0_m5;
int32_t a0_t167 = a0_f23(a0_t168,a0_t170);
int32_t a0_v171 = a0_t167;
int32_t a0_t174 = (int32_t)(0ULL);
a0_s2 a0_t175 = a0_v162;
int32_t a0_t176 = a0_t175.a0_m6;
int32_t a0_t173 = a0_f23(a0_t174,a0_t176);
int32_t a0_v177 = a0_t173;
a0_s2 a0_t180 = a0_v162;
int32_t a0_t181 = a0_t180.a0_m5;
a0_s2 a0_t182 = a0_v162;
int32_t a0_t183 = a0_t182.a0_m7;
int32_t a0_t184 = a0_v136;
int32_t a0_t179 = a0_f36(a0_t181,a0_t183,a0_t184);
int32_t a0_v185 = a0_t179;
a0_s2 a0_t188 = a0_v162;
int32_t a0_t189 = a0_t188.a0_m6;
a0_s2 a0_t190 = a0_v162;
int32_t a0_t191 = a0_t190.a0_m8;
int32_t a0_t192 = a0_v137;
int32_t a0_t187 = a0_f36(a0_t189,a0_t191,a0_t192);
int32_t a0_v193 = a0_t187;
int32_t a0_t194 = a0_v185;
int32_t a0_t195 = a0_v171;
bool a0_t196 = a0_t194>a0_t195;
bool a0_t200 = a0_t196;
if (a0_t200) {
int32_t a0_t197 = a0_v193;
int32_t a0_t198 = a0_v177;
bool a0_t199 = a0_t197>a0_t198;
a0_t200 = a0_t199;
}
if (a0_t200) {
int32_t a0_t204 = a0_v171;
int32_t a0_t206 = a0_v177;
int32_t a0_t208 = a0_v185;
int32_t a0_t209 = a0_v171;
int32_t a0_t210 = (int32_t)((uint64_t)a0_t208-(uint64_t)a0_t209);
int32_t a0_t212 = a0_v193;
int32_t a0_t213 = a0_v177;
int32_t a0_t214 = (int32_t)((uint64_t)a0_t212-(uint64_t)a0_t213);
a0_s2 a0_t202;
a0_t202.a0_m5 = a0_t204;
a0_t202.a0_m6 = a0_t206;
a0_t202.a0_m7 = a0_t210;
a0_t202.a0_m8 = a0_t214;
a0_s2 a0_v215 = a0_t202;
uint32_t a0_t216 = (uint32_t)(0ULL);
uint32_t a0_v217 = a0_t216;
while (true) {
uint32_t a0_t218 = a0_v217;
uint32_t a0_t219 = a0_v152;
bool a0_t220 = a0_t218<a0_t219;
if (!a0_t220) break;
{
a0_s2* a0_t222 = a0_v138;
uint32_t a0_t223 = a0_v217;
void *a0_p224 = (uint8_t*)a0_t222 + (intptr_t)a0_t223 * (intptr_t)sizeof(a0_s2);
a0_s2 a0_t224;
__builtin_memcpy(&a0_t224,a0_p224,sizeof(a0_t224));
a0_s2 a0_v225 = a0_t224;
a0_s2 a0_t228 = a0_v225;
a0_s2 a0_t229 = a0_v215;
a0_s2 a0_t227 = a0_f77(a0_t228,a0_t229);
a0_s2 a0_v230 = a0_t227;
a0_s2 a0_t233 = a0_v230;
int64_t a0_t232 = a0_f66(a0_t233);
a0_s2 a0_t236 = a0_v225;
int64_t a0_t235 = a0_f66(a0_t236);
a0_s2 a0_t239 = a0_v215;
int64_t a0_t238 = a0_f66(a0_t239);
int64_t a0_t240 = (int64_t)((uint64_t)a0_t235+(uint64_t)a0_t238);
int64_t a0_t241 = (int64_t)(16ULL);
int64_t a0_t242 = (int64_t)((uint64_t)a0_t240+(uint64_t)a0_t241);
bool a0_t243 = a0_t232<=a0_t242;
if (a0_t243) {
void *a0_p245 = (void*)&a0_v152;
uint32_t a0_t245;
__builtin_memcpy(&a0_t245,a0_p245,sizeof(a0_t245));
uint32_t a0_t246 = (uint32_t)(1ULL);
uint32_t a0_t247 = (uint32_t)((uint64_t)a0_t245-(uint64_t)a0_t246);
__builtin_memcpy(a0_p245,&a0_t247,sizeof(a0_t247));
a0_s2* a0_t248 = a0_v138;
uint32_t a0_t249 = a0_v217;
void *a0_p250 = (uint8_t*)a0_t248 + (intptr_t)a0_t249 * (intptr_t)sizeof(a0_s2);
a0_s2* a0_t251 = a0_v138;
uint32_t a0_t252 = a0_v152;
void *a0_p253 = (uint8_t*)a0_t251 + (intptr_t)a0_t252 * (intptr_t)sizeof(a0_s2);
a0_s2 a0_t253;
__builtin_memcpy(&a0_t253,a0_p253,sizeof(a0_t253));
__builtin_memcpy(a0_p250,&a0_t253,sizeof(a0_t253));
void *a0_p255 = (void*)&a0_v215;
a0_s2 a0_t256 = a0_v230;
__builtin_memcpy(a0_p255,&a0_t256,sizeof(a0_t256));
void *a0_p258 = (void*)&a0_v217;
uint32_t a0_t259 = (uint32_t)(0ULL);
__builtin_memcpy(a0_p258,&a0_t259,sizeof(a0_t259));
}
else {
{
void *a0_p263 = (void*)&a0_v217;
uint32_t a0_t263;
__builtin_memcpy(&a0_t263,a0_p263,sizeof(a0_t263));
uint32_t a0_t264 = (uint32_t)(1ULL);
uint32_t a0_t265 = (uint32_t)((uint64_t)a0_t263+(uint64_t)a0_t264);
__builtin_memcpy(a0_p263,&a0_t265,sizeof(a0_t265));
}
}
}
}
uint32_t a0_t267 = a0_v152;
uint32_t a0_t268 = (uint32_t)(8ULL);
bool a0_t269 = a0_t267==a0_t268;
if (a0_t269) {
while (true) {
uint32_t a0_t271 = a0_v152;
uint32_t a0_t272 = (uint32_t)(0ULL);
bool a0_t273 = a0_t271>a0_t272;
if (!a0_t273) break;
{
void *a0_p275 = (void*)&a0_v152;
uint32_t a0_t275;
__builtin_memcpy(&a0_t275,a0_p275,sizeof(a0_t275));
uint32_t a0_t276 = (uint32_t)(1ULL);
uint32_t a0_t277 = (uint32_t)((uint64_t)a0_t275-(uint64_t)a0_t276);
__builtin_memcpy(a0_p275,&a0_t277,sizeof(a0_t277));
void *a0_p278 = (void*)&a0_v215;
a0_s2* a0_t281 = a0_v138;
uint32_t a0_t282 = a0_v152;
void *a0_p283 = (uint8_t*)a0_t281 + (intptr_t)a0_t282 * (intptr_t)sizeof(a0_s2);
a0_s2 a0_t283;
__builtin_memcpy(&a0_t283,a0_p283,sizeof(a0_t283));
a0_s2 a0_t284 = a0_v215;
a0_s2 a0_t280 = a0_f77(a0_t283,a0_t284);
__builtin_memcpy(a0_p278,&a0_t280,sizeof(a0_t280));
}
}
}
a0_s2 a0_t288 = a0_v215;
int32_t a0_t289 = a0_t288.a0_m7;
int32_t a0_t290 = a0_v136;
bool a0_t291 = a0_t289==a0_t290;
bool a0_t296 = a0_t291;
if (a0_t296) {
a0_s2 a0_t292 = a0_v215;
int32_t a0_t293 = a0_t292.a0_m8;
int32_t a0_t294 = a0_v137;
bool a0_t295 = a0_t293==a0_t294;
a0_t296 = a0_t295;
}
if (a0_t296) {
a0_s2* a0_t298 = a0_v138;
int64_t a0_t299 = (int64_t)(0ULL);
void *a0_p300 = (uint8_t*)a0_t298 + (intptr_t)a0_t299 * (intptr_t)sizeof(a0_s2);
a0_s2 a0_t301 = a0_v215;
__builtin_memcpy(a0_p300,&a0_t301,sizeof(a0_t301));
uint32_t a0_t303 = (uint32_t)(1ULL);
return a0_t303;
}
a0_s2* a0_t306 = a0_v138;
uint32_t a0_t307 = a0_v152;
void *a0_p308 = (uint8_t*)a0_t306 + (intptr_t)a0_t307 * (intptr_t)sizeof(a0_s2);
a0_s2 a0_t309 = a0_v215;
__builtin_memcpy(a0_p308,&a0_t309,sizeof(a0_t309));
void *a0_p311 = (void*)&a0_v152;
uint32_t a0_t311;
__builtin_memcpy(&a0_t311,a0_p311,sizeof(a0_t311));
uint32_t a0_t312 = (uint32_t)(1ULL);
uint32_t a0_t313 = (uint32_t)((uint64_t)a0_t311+(uint64_t)a0_t312);
__builtin_memcpy(a0_p311,&a0_t313,sizeof(a0_t313));
}
}
}
uint32_t a0_t316 = a0_v152;
return a0_t316;
}
void cw_bgra_v1(uint32_t* a0_v320,uint32_t a0_v321,uint32_t a0_v322,uint32_t a0_v323) {
uint32_t a0_t325 = (uint32_t)(0ULL);
uint32_t a0_v326 = a0_t325;
uint32_t a0_t327 = a0_v322;
uint32_t a0_t328 = (uint32_t)(0ULL);
bool a0_t329 = a0_t327==a0_t328;
if (a0_t329) {
while (true) {
uint32_t a0_t331 = a0_v326;
uint32_t a0_t332 = a0_v321;
bool a0_t333 = a0_t331<a0_t332;
if (!a0_t333) break;
{
uint32_t* a0_t335 = a0_v320;
uint32_t a0_t336 = a0_v326;
void *a0_p337 = (uint8_t*)a0_t335 + (intptr_t)a0_t336 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t337;
__builtin_memcpy(&a0_t337,a0_p337,sizeof(a0_t337));
uint32_t a0_v338 = a0_t337;
uint32_t* a0_t339 = a0_v320;
uint32_t a0_t340 = a0_v326;
void *a0_p341 = (uint8_t*)a0_t339 + (intptr_t)a0_t340 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t342 = a0_v338;
uint32_t a0_t343 = (uint32_t)(4278255360ULL);
uint32_t a0_t344 = a0_t342&a0_t343;
uint32_t a0_t345 = a0_v338;
uint32_t a0_t346 = (uint32_t)(255ULL);
uint32_t a0_t347 = a0_t345&a0_t346;
uint32_t a0_t348 = (uint32_t)(16ULL);
uint32_t a0_t349 = (uint32_t)((uint64_t)a0_t347<<((uint64_t)a0_t348 & 31));
uint32_t a0_t350 = a0_t344|a0_t349;
uint32_t a0_t351 = a0_v338;
uint32_t a0_t352 = (uint32_t)(16ULL);
uint32_t a0_t353 = a0_t351 >> ((uint64_t)a0_t352 & 31);
uint32_t a0_t354 = (uint32_t)(255ULL);
uint32_t a0_t355 = a0_t353&a0_t354;
uint32_t a0_t356 = a0_t350|a0_t355;
uint32_t a0_t357 = a0_v323;
uint32_t a0_t358 = a0_t356|a0_t357;
__builtin_memcpy(a0_p341,&a0_t358,sizeof(a0_t358));
void *a0_p360 = (void*)&a0_v326;
uint32_t a0_t360;
__builtin_memcpy(&a0_t360,a0_p360,sizeof(a0_t360));
uint32_t a0_t361 = (uint32_t)(1ULL);
uint32_t a0_t362 = (uint32_t)((uint64_t)a0_t360+(uint64_t)a0_t361);
__builtin_memcpy(a0_p360,&a0_t362,sizeof(a0_t362));
}
}
}
else {
uint32_t a0_t365 = a0_v322;
uint32_t a0_t366 = (uint32_t)(1ULL);
bool a0_t367 = a0_t365==a0_t366;
if (a0_t367) {
while (true) {
uint32_t a0_t369 = a0_v326;
uint32_t a0_t370 = a0_v321;
bool a0_t371 = a0_t369<a0_t370;
if (!a0_t371) break;
{
uint32_t* a0_t373 = a0_v320;
uint32_t a0_t374 = a0_v326;
void *a0_p375 = (uint8_t*)a0_t373 + (intptr_t)a0_t374 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t375;
__builtin_memcpy(&a0_t375,a0_p375,sizeof(a0_t375));
uint32_t a0_v376 = a0_t375;
uint32_t* a0_t377 = a0_v320;
uint32_t a0_t378 = a0_v326;
void *a0_p379 = (uint8_t*)a0_t377 + (intptr_t)a0_t378 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t380 = a0_v376;
uint32_t a0_t381 = (uint32_t)(8ULL);
uint32_t a0_t382 = a0_t380 >> ((uint64_t)a0_t381 & 31);
uint32_t a0_t383 = a0_v376;
uint32_t a0_t384 = (uint32_t)(24ULL);
uint32_t a0_t385 = (uint32_t)((uint64_t)a0_t383<<((uint64_t)a0_t384 & 31));
uint32_t a0_t386 = a0_t382|a0_t385;
uint32_t a0_t387 = a0_v323;
uint32_t a0_t388 = a0_t386|a0_t387;
__builtin_memcpy(a0_p379,&a0_t388,sizeof(a0_t388));
void *a0_p390 = (void*)&a0_v326;
uint32_t a0_t390;
__builtin_memcpy(&a0_t390,a0_p390,sizeof(a0_t390));
uint32_t a0_t391 = (uint32_t)(1ULL);
uint32_t a0_t392 = (uint32_t)((uint64_t)a0_t390+(uint64_t)a0_t391);
__builtin_memcpy(a0_p390,&a0_t392,sizeof(a0_t392));
}
}
}
else {
{
while (true) {
uint32_t a0_t396 = a0_v326;
uint32_t a0_t397 = a0_v321;
bool a0_t398 = a0_t396<a0_t397;
if (!a0_t398) break;
{
uint32_t* a0_t400 = a0_v320;
uint32_t a0_t401 = a0_v326;
void *a0_p402 = (uint8_t*)a0_t400 + (intptr_t)a0_t401 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t402;
__builtin_memcpy(&a0_t402,a0_p402,sizeof(a0_t402));
uint32_t a0_v403 = a0_t402;
uint32_t* a0_t404 = a0_v320;
uint32_t a0_t405 = a0_v326;
void *a0_p406 = (uint8_t*)a0_t404 + (intptr_t)a0_t405 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t407 = a0_v403;
uint32_t a0_t408 = (uint32_t)(24ULL);
uint32_t a0_t409 = a0_t407 >> ((uint64_t)a0_t408 & 31);
uint32_t a0_t410 = a0_v403;
uint32_t a0_t411 = (uint32_t)(8ULL);
uint32_t a0_t412 = a0_t410 >> ((uint64_t)a0_t411 & 31);
uint32_t a0_t413 = (uint32_t)(65280ULL);
uint32_t a0_t414 = a0_t412&a0_t413;
uint32_t a0_t415 = a0_t409|a0_t414;
uint32_t a0_t416 = a0_v403;
uint32_t a0_t417 = (uint32_t)(65280ULL);
uint32_t a0_t418 = a0_t416&a0_t417;
uint32_t a0_t419 = (uint32_t)(8ULL);
uint32_t a0_t420 = (uint32_t)((uint64_t)a0_t418<<((uint64_t)a0_t419 & 31));
uint32_t a0_t421 = a0_t415|a0_t420;
uint32_t a0_t422 = a0_v403;
uint32_t a0_t423 = (uint32_t)(24ULL);
uint32_t a0_t424 = (uint32_t)((uint64_t)a0_t422<<((uint64_t)a0_t423 & 31));
uint32_t a0_t425 = a0_t421|a0_t424;
uint32_t a0_t426 = a0_v323;
uint32_t a0_t427 = a0_t425|a0_t426;
__builtin_memcpy(a0_p406,&a0_t427,sizeof(a0_t427));
void *a0_p429 = (void*)&a0_v326;
uint32_t a0_t429;
__builtin_memcpy(&a0_t429,a0_p429,sizeof(a0_t429));
uint32_t a0_t430 = (uint32_t)(1ULL);
uint32_t a0_t431 = (uint32_t)((uint64_t)a0_t429+(uint64_t)a0_t430);
__builtin_memcpy(a0_p429,&a0_t431,sizeof(a0_t431));
}
}
}
}
}
}
static uint32_t a0_f443(a0_s433* a0_v445,uint64_t a0_v446,uint64_t a0_v447) {
a0_s433* a0_t449 = a0_v445;
void *a0_p450 = (uint8_t*)a0_t449 + 0ULL;
uint64_t a0_t451 = a0_v446;
__builtin_memcpy(a0_p450,&a0_t451,sizeof(a0_t451));
a0_s433* a0_t453 = a0_v445;
void *a0_p454 = (uint8_t*)a0_t453 + 8ULL;
uint64_t a0_t455 = (uint64_t)(0ULL);
__builtin_memcpy(a0_p454,&a0_t455,sizeof(a0_t455));
a0_s433* a0_t457 = a0_v445;
void *a0_p458 = (uint8_t*)a0_t457 + 16ULL;
uint64_t a0_t459 = a0_v446;
__builtin_memcpy(a0_p458,&a0_t459,sizeof(a0_t459));
a0_s433* a0_t461 = a0_v445;
void *a0_p462 = (uint8_t*)a0_t461 + 24ULL;
uint64_t a0_t463 = a0_v447;
__builtin_memcpy(a0_p462,&a0_t463,sizeof(a0_t463));
a0_s433* a0_t465 = a0_v445;
void *a0_p466 = (uint8_t*)a0_t465 + 32ULL;
uint64_t a0_t467 = a0_v447;
__builtin_memcpy(a0_p466,&a0_t467,sizeof(a0_t467));
a0_s433* a0_t469 = a0_v445;
void *a0_p470 = (uint8_t*)a0_t469 + 40ULL;
uint64_t a0_t471 = (uint64_t)(0ULL);
__builtin_memcpy(a0_p470,&a0_t471,sizeof(a0_t471));
a0_s433* a0_t473 = a0_v445;
void *a0_p474 = (uint8_t*)a0_t473 + 48ULL;
uint64_t a0_t475 = (uint64_t)(0ULL);
__builtin_memcpy(a0_p474,&a0_t475,sizeof(a0_t475));
uint32_t a0_t477 = (uint32_t)(2ULL);
return a0_t477;
}
static uint32_t a0_f479(a0_s433* a0_v480,uint64_t a0_v481,uint64_t a0_v482,uint64_t a0_v483,bool a0_v485) {
a0_s433* a0_t487 = a0_v480;
uint64_t a0_t488 = (uint64_t)(uintptr_t)a0_t487;
uint64_t a0_t489 = (uint64_t)(0ULL);
bool a0_t490 = a0_t488==a0_t489;
if (a0_t490) {
uint32_t a0_t492 = (uint32_t)(2ULL);
return a0_t492;
}
a0_s433* a0_t495 = a0_v480;
void *a0_p496 = (uint8_t*)a0_t495 + 0ULL;
uint64_t a0_t496;
__builtin_memcpy(&a0_t496,a0_p496,sizeof(a0_t496));
uint64_t a0_t497 = (uint64_t)(0ULL);
bool a0_t498 = a0_t496==a0_t497;
bool a0_t503 = a0_t498;
if (!a0_t503) {
uint64_t a0_t499 = a0_v481;
a0_s433* a0_t500 = a0_v480;
void *a0_p501 = (uint8_t*)a0_t500 + 0ULL;
uint64_t a0_t501;
__builtin_memcpy(&a0_t501,a0_p501,sizeof(a0_t501));
bool a0_t502 = a0_t499<=a0_t501;
a0_t503 = a0_t502;
}
bool a0_t508 = a0_t503;
if (!a0_t508) {
uint64_t a0_t504 = a0_v482;
a0_s433* a0_t505 = a0_v480;
void *a0_p506 = (uint8_t*)a0_t505 + 32ULL;
uint64_t a0_t506;
__builtin_memcpy(&a0_t506,a0_p506,sizeof(a0_t506));
bool a0_t507 = a0_t504<a0_t506;
a0_t508 = a0_t507;
}
if (a0_t508) {
a0_s433* a0_t512 = a0_v480;
uint64_t a0_t513 = a0_v481;
uint64_t a0_t514 = a0_v482;
uint32_t a0_t511 = a0_f443(a0_t512,a0_t513,a0_t514);
return a0_t511;
}
uint64_t a0_t517 = a0_v481;
a0_s433* a0_t518 = a0_v480;
void *a0_p519 = (uint8_t*)a0_t518 + 0ULL;
uint64_t a0_t519;
__builtin_memcpy(&a0_t519,a0_p519,sizeof(a0_t519));
uint64_t a0_t520 = (uint64_t)((uint64_t)a0_t517-(uint64_t)a0_t519);
uint64_t a0_v521 = a0_t520;
uint64_t a0_t522 = a0_v521;
uint64_t a0_t523 = (uint64_t)(1000000ULL);
bool a0_t524 = a0_t522<a0_t523;
bool a0_t528 = a0_t524;
if (!a0_t528) {
uint64_t a0_t525 = a0_v521;
uint64_t a0_t526 = (uint64_t)(125000000ULL);
bool a0_t527 = a0_t525>a0_t526;
a0_t528 = a0_t527;
}
if (a0_t528) {
a0_s433* a0_t532 = a0_v480;
uint64_t a0_t533 = a0_v481;
uint64_t a0_t534 = a0_v482;
uint32_t a0_t531 = a0_f443(a0_t532,a0_t533,a0_t534);
return a0_t531;
}
a0_s433* a0_t537 = a0_v480;
void *a0_p538 = (uint8_t*)a0_t537 + 8ULL;
uint64_t a0_t538;
__builtin_memcpy(&a0_t538,a0_p538,sizeof(a0_t538));
uint64_t a0_t539 = (uint64_t)(0ULL);
bool a0_t540 = a0_t538==a0_t539;
if (a0_t540) {
uint64_t a0_t542 = a0_v483;
uint64_t a0_t543 = (uint64_t)(1000000ULL);
bool a0_t544 = a0_t542>=a0_t543;
bool a0_t548 = a0_t544;
if (a0_t548) {
uint64_t a0_t545 = a0_v483;
uint64_t a0_t546 = (uint64_t)(125000000ULL);
bool a0_t547 = a0_t545<=a0_t546;
a0_t548 = a0_t547;
}
bool a0_t556 = a0_t548;
if (a0_t556) {
uint64_t a0_t549 = a0_v521;
uint64_t a0_t550 = a0_v483;
uint64_t a0_t551 = a0_v483;
uint64_t a0_t552 = (uint64_t)(4ULL);
uint64_t a0_t553 = (uint64_t)a0_udiv(a0_t551,a0_t552,64,0);
uint64_t a0_t554 = (uint64_t)((uint64_t)a0_t550+(uint64_t)a0_t553);
bool a0_t555 = a0_t549>a0_t554;
a0_t556 = a0_t555;
}
if (a0_t556) {
a0_s433* a0_t560 = a0_v480;
uint64_t a0_t561 = a0_v481;
uint64_t a0_t562 = a0_v482;
uint32_t a0_t559 = a0_f443(a0_t560,a0_t561,a0_t562);
return a0_t559;
}
a0_s433* a0_t565 = a0_v480;
void *a0_p566 = (uint8_t*)a0_t565 + 8ULL;
uint64_t a0_t567 = a0_v521;
__builtin_memcpy(a0_p566,&a0_t567,sizeof(a0_t567));
}
a0_s433* a0_t570 = a0_v480;
void *a0_p571 = (uint8_t*)a0_t570 + 8ULL;
uint64_t a0_t571;
__builtin_memcpy(&a0_t571,a0_p571,sizeof(a0_t571));
uint64_t a0_v572 = a0_t571;
uint64_t a0_t573 = a0_v572;
uint64_t a0_t574 = (uint64_t)(12ULL);
uint64_t a0_t575 = (uint64_t)a0_udiv(a0_t573,a0_t574,64,0);
uint64_t a0_v576 = a0_t575;
uint64_t a0_t577 = a0_v521;
uint64_t a0_t578 = a0_v572;
uint64_t a0_t579 = a0_v576;
uint64_t a0_t580 = (uint64_t)((uint64_t)a0_t578-(uint64_t)a0_t579);
bool a0_t581 = a0_t577<a0_t580;
bool a0_t587 = a0_t581;
if (!a0_t587) {
uint64_t a0_t582 = a0_v521;
uint64_t a0_t583 = a0_v572;
uint64_t a0_t584 = a0_v576;
uint64_t a0_t585 = (uint64_t)((uint64_t)a0_t583+(uint64_t)a0_t584);
bool a0_t586 = a0_t582>a0_t585;
a0_t587 = a0_t586;
}
if (a0_t587) {
uint64_t a0_t589 = a0_v521;
uint64_t a0_t590 = (uint64_t)(2ULL);
uint64_t a0_t591 = a0_v572;
uint64_t a0_t592 = (uint64_t)((uint64_t)a0_t590*(uint64_t)a0_t591);
uint64_t a0_t593 = a0_v576;
uint64_t a0_t594 = (uint64_t)((uint64_t)a0_t592-(uint64_t)a0_t593);
bool a0_t595 = a0_t589<a0_t594;
bool a0_t603 = a0_t595;
if (!a0_t603) {
uint64_t a0_t596 = a0_v521;
uint64_t a0_t597 = (uint64_t)(2ULL);
uint64_t a0_t598 = a0_v572;
uint64_t a0_t599 = (uint64_t)((uint64_t)a0_t597*(uint64_t)a0_t598);
uint64_t a0_t600 = a0_v576;
uint64_t a0_t601 = (uint64_t)((uint64_t)a0_t599+(uint64_t)a0_t600);
bool a0_t602 = a0_t596>a0_t601;
a0_t603 = a0_t602;
}
bool a0_t608 = a0_t603;
if (!a0_t608) {
a0_s433* a0_t604 = a0_v480;
void *a0_p605 = (uint8_t*)a0_t604 + 48ULL;
uint64_t a0_t605;
__builtin_memcpy(&a0_t605,a0_p605,sizeof(a0_t605));
uint64_t a0_t606 = (uint64_t)(0ULL);
bool a0_t607 = a0_t605!=a0_t606;
a0_t608 = a0_t607;
}
if (a0_t608) {
a0_s433* a0_t612 = a0_v480;
uint64_t a0_t613 = a0_v481;
uint64_t a0_t614 = a0_v482;
uint32_t a0_t611 = a0_f443(a0_t612,a0_t613,a0_t614);
return a0_t611;
}
bool a0_t617 = a0_v485;
if (a0_t617) {
a0_s433* a0_t621 = a0_v480;
uint64_t a0_t622 = a0_v481;
uint64_t a0_t623 = a0_v482;
uint32_t a0_t620 = a0_f443(a0_t621,a0_t622,a0_t623);
return a0_t620;
}
a0_s433* a0_t626 = a0_v480;
void *a0_p627 = (uint8_t*)a0_t626 + 48ULL;
uint64_t a0_t628 = (uint64_t)(1ULL);
__builtin_memcpy(a0_p627,&a0_t628,sizeof(a0_t628));
}
a0_s433* a0_t631 = a0_v480;
void *a0_p632 = (uint8_t*)a0_t631 + 0ULL;
uint64_t a0_t633 = a0_v481;
__builtin_memcpy(a0_p632,&a0_t633,sizeof(a0_t633));
a0_s433* a0_t635 = a0_v480;
void *a0_p636 = (uint8_t*)a0_t635 + 32ULL;
uint64_t a0_t637 = a0_v482;
__builtin_memcpy(a0_p636,&a0_t637,sizeof(a0_t637));
uint64_t a0_t639 = a0_v481;
a0_s433* a0_t640 = a0_v480;
void *a0_p641 = (uint8_t*)a0_t640 + 16ULL;
uint64_t a0_t641;
__builtin_memcpy(&a0_t641,a0_p641,sizeof(a0_t641));
uint64_t a0_t642 = (uint64_t)((uint64_t)a0_t639-(uint64_t)a0_t641);
uint64_t a0_v643 = a0_t642;
uint64_t a0_t644 = a0_v643;
uint64_t a0_t645 = (uint64_t)(8ULL);
uint64_t a0_t646 = a0_v572;
uint64_t a0_t647 = (uint64_t)((uint64_t)a0_t645*(uint64_t)a0_t646);
uint64_t a0_t648 = a0_v576;
uint64_t a0_t649 = (uint64_t)((uint64_t)a0_t647-(uint64_t)a0_t648);
bool a0_t650 = a0_t644>=a0_t649;
if (a0_t650) {
uint64_t a0_t652 = a0_v643;
uint64_t a0_t653 = a0_v572;
uint64_t a0_t654 = (uint64_t)(2ULL);
uint64_t a0_t655 = (uint64_t)a0_udiv(a0_t653,a0_t654,64,0);
uint64_t a0_t656 = (uint64_t)((uint64_t)a0_t652+(uint64_t)a0_t655);
uint64_t a0_t657 = a0_v572;
uint64_t a0_t658 = (uint64_t)a0_udiv(a0_t656,a0_t657,64,0);
uint64_t a0_v659 = a0_t658;
uint64_t a0_t660 = a0_v482;
a0_s433* a0_t661 = a0_v480;
void *a0_p662 = (uint8_t*)a0_t661 + 24ULL;
uint64_t a0_t662;
__builtin_memcpy(&a0_t662,a0_p662,sizeof(a0_t662));
uint64_t a0_t663 = (uint64_t)((uint64_t)a0_t660-(uint64_t)a0_t662);
uint64_t a0_v664 = a0_t663;
uint64_t a0_t665 = a0_v659;
uint64_t a0_v666 = a0_t665;
bool a0_t667 = a0_v485;
if (a0_t667) {
void *a0_p669 = (void*)&a0_v666;
uint64_t a0_t670 = a0_v659;
uint64_t a0_t671 = (uint64_t)(1ULL);
uint64_t a0_t672 = (uint64_t)((uint64_t)a0_t670+(uint64_t)a0_t671);
uint64_t a0_t673 = (uint64_t)(2ULL);
uint64_t a0_t674 = (uint64_t)a0_udiv(a0_t672,a0_t673,64,0);
__builtin_memcpy(a0_p669,&a0_t674,sizeof(a0_t674));
a0_s433* a0_t676 = a0_v480;
void *a0_p677 = (uint8_t*)a0_t676 + 40ULL;
uint64_t a0_t677;
__builtin_memcpy(&a0_t677,a0_p677,sizeof(a0_t677));
uint64_t a0_t678 = (uint64_t)(2ULL);
bool a0_t679 = a0_t677==a0_t678;
if (a0_t679) {
void *a0_p681 = (void*)&a0_v666;
uint64_t a0_t682 = a0_v659;
uint64_t a0_t683 = (uint64_t)(3ULL);
uint64_t a0_t684 = (uint64_t)((uint64_t)a0_t682+(uint64_t)a0_t683);
uint64_t a0_t685 = (uint64_t)(4ULL);
uint64_t a0_t686 = (uint64_t)a0_udiv(a0_t684,a0_t685,64,0);
__builtin_memcpy(a0_p681,&a0_t686,sizeof(a0_t686));
}
}
uint64_t a0_t690 = a0_v664;
uint64_t a0_t691 = a0_v659;
uint64_t a0_t692 = a0_v666;
uint64_t a0_t693 = (uint64_t)((uint64_t)a0_t691+(uint64_t)a0_t692);
bool a0_t694 = a0_t690<a0_t693;
if (a0_t694) {
a0_s433* a0_t696 = a0_v480;
void *a0_p697 = (uint8_t*)a0_t696 + 40ULL;
uint64_t a0_t698 = (uint64_t)(0ULL);
__builtin_memcpy(a0_p697,&a0_t698,sizeof(a0_t698));
}
else {
a0_s433* a0_t701 = a0_v480;
void *a0_p702 = (uint8_t*)a0_t701 + 40ULL;
uint64_t a0_t702;
__builtin_memcpy(&a0_t702,a0_p702,sizeof(a0_t702));
uint64_t a0_t703 = (uint64_t)(2ULL);
bool a0_t704 = a0_t702<a0_t703;
if (a0_t704) {
a0_s433* a0_t706 = a0_v480;
void *a0_p707 = (uint8_t*)a0_t706 + 48ULL;
uint64_t a0_t707;
__builtin_memcpy(&a0_t707,a0_p707,sizeof(a0_t707));
uint64_t a0_t708 = (uint64_t)(0ULL);
bool a0_t709 = a0_t707!=a0_t708;
if (a0_t709) {
a0_s433* a0_t711 = a0_v480;
void *a0_p712 = (uint8_t*)a0_t711 + 40ULL;
uint64_t a0_t713 = (uint64_t)(0ULL);
__builtin_memcpy(a0_p712,&a0_t713,sizeof(a0_t713));
}
else {
{
a0_s433* a0_t717 = a0_v480;
void *a0_p718 = (uint8_t*)a0_t717 + 40ULL;
uint64_t a0_t718;
__builtin_memcpy(&a0_t718,a0_p718,sizeof(a0_t718));
uint64_t a0_t719 = (uint64_t)(1ULL);
uint64_t a0_t720 = (uint64_t)((uint64_t)a0_t718+(uint64_t)a0_t719);
__builtin_memcpy(a0_p718,&a0_t720,sizeof(a0_t720));
}
}
}
}
a0_s433* a0_t722 = a0_v480;
void *a0_p723 = (uint8_t*)a0_t722 + 16ULL;
uint64_t a0_t724 = a0_v481;
__builtin_memcpy(a0_p723,&a0_t724,sizeof(a0_t724));
a0_s433* a0_t726 = a0_v480;
void *a0_p727 = (uint8_t*)a0_t726 + 24ULL;
uint64_t a0_t728 = a0_v482;
__builtin_memcpy(a0_p727,&a0_t728,sizeof(a0_t728));
a0_s433* a0_t730 = a0_v480;
void *a0_p731 = (uint8_t*)a0_t730 + 48ULL;
uint64_t a0_t732 = (uint64_t)(0ULL);
__builtin_memcpy(a0_p731,&a0_t732,sizeof(a0_t732));
}
a0_s433* a0_t735 = a0_v480;
void *a0_p736 = (uint8_t*)a0_t735 + 40ULL;
uint64_t a0_t736;
__builtin_memcpy(&a0_t736,a0_p736,sizeof(a0_t736));
uint64_t a0_t737 = (uint64_t)(2ULL);
bool a0_t738 = a0_t736==a0_t737;
if (a0_t738) {
uint32_t a0_t740 = (uint32_t)(1ULL);
return a0_t740;
}
uint32_t a0_t743 = (uint32_t)(2ULL);
return a0_t743;
}
uint32_t cw_display_budget_v1(a0_s433* a0_v746,uint64_t a0_v747,uint64_t a0_v748,uint64_t a0_v749) {
a0_s433* a0_t753 = a0_v746;
uint64_t a0_t754 = a0_v747;
uint64_t a0_t755 = a0_v748;
uint64_t a0_t756 = a0_v749;
bool a0_t757 = false;
uint32_t a0_t752 = a0_f479(a0_t753,a0_t754,a0_t755,a0_t756,a0_t757);
return a0_t752;
}
uint32_t cw_shared_budget_v1(a0_s433* a0_v760,uint64_t a0_v761,uint64_t a0_v762,uint64_t a0_v763) {
a0_s433* a0_t767 = a0_v760;
uint64_t a0_t768 = a0_v761;
uint64_t a0_t769 = a0_v762;
uint64_t a0_t770 = a0_v763;
bool a0_t771 = true;
uint32_t a0_t766 = a0_f479(a0_t767,a0_t768,a0_t769,a0_t770,a0_t771);
return a0_t766;
}
