// Copyright 2013 Google Inc. All Rights Reserved.
// Distributed under the MIT license in licenses/BROTLI-MIT.txt.
// Calls the actual public one-shot BrotliDecoderDecompress of the pinned
// archive; no decoder algorithm is included. Each request is
// "oneshot KIND CAPACITY HEX": KIND 0 passes a caller buffer of CAPACITY
// bytes preset to 0xcc, KIND 1 a NULL decoded buffer with *decoded_size =
// CAPACITY, KIND 2 a NULL encoded buffer (HEX must be empty) and a caller
// buffer. The response is the result, the returned *decoded_size and the whole
// caller buffer: its bytes when CAPACITY <= 4096, otherwise '#' and the
// FNV-1a 64 hash of all CAPACITY bytes.
#include <brotli/decode.h>
#include <cstdint>
#include <cstdio>
#include <iostream>
#include <sstream>
#include <stdexcept>
#include <string>
#include <vector>
static std::vector<uint8_t> Bytes(const std::string& h) {
  std::vector<uint8_t> v;if(h=="-")return v;
  if(h.size()%2)throw std::runtime_error("odd hex");
  for(size_t i=0;i<h.size();i+=2)v.push_back(static_cast<uint8_t>(std::stoul(h.substr(i,2),nullptr,16)));return v;
}
static void Buffer(const uint8_t* p,size_t n){
  if(n>4096){uint64_t h=14695981039346656037ull;for(size_t i=0;i<n;++i){h^=p[i];h*=1099511628211ull;}
    char text[17];std::snprintf(text,sizeof(text),"%016llx",static_cast<unsigned long long>(h));std::cout<<'#'<<text;return;}
  const char*d="0123456789abcdef";if(!n){std::cout<<'-';return;}for(size_t i=0;i<n;++i)std::cout<<d[p[i]>>4]<<d[p[i]&15];
}
int main(){try{std::string line;while(std::getline(std::cin,line)){
  std::istringstream in(line);std::string op,hex;unsigned kind;size_t capacity;in>>op>>kind>>capacity>>hex;
  if(!in||op!="oneshot"||kind>2||(kind!=1&&capacity>(1u<<20)))throw std::runtime_error("invalid one-shot request");
  auto data=Bytes(hex);if(kind==2&&!data.empty())throw std::runtime_error("NULL input needs empty data");
  // One extra byte keeps a zero-capacity caller buffer non-NULL.
  std::vector<uint8_t> output(kind==1?0:capacity+1,0xcc);
  const uint8_t* encoded=kind==2?nullptr:data.data();uint8_t* decoded=kind==1?nullptr:output.data();
  size_t size=capacity;
  auto r=BrotliDecoderDecompress(data.size(),encoded,&size,decoded);
  std::cout<<'R'<<unsigned(r)<<':'<<size<<':';
  if(kind==1)std::cout<<'-';else Buffer(output.data(),capacity);
  std::cout<<'\n';
}}catch(const std::exception&e){std::cerr<<e.what()<<'\n';return 1;}}
