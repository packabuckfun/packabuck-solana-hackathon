use anchor_lang::prelude::*;
use anchor_lang::solana_program::{instruction::{Instruction,AccountMeta},program::invoke_signed};
use crate::{Card,LaunchError};
pub const PROGRAM:Pubkey=pubkey!("metaqbxxUerdq28cj1RbAWkYQm3ybzjb6a8bt518x1s");
fn quoted(s:&str)->String{format!("\"{}\"",s.replace('\\',"\\\\").replace('"',"\\\""))}
pub fn symbol(original:&str)->String{let s:String=original.chars().filter(|c|c.is_ascii_alphanumeric()).take(6).map(|c|c.to_ascii_uppercase()).collect();if s.is_empty(){"CARD".into()}else{s}}
fn hex(bytes:&[u8])->String{bytes.iter().map(|b|format!("{b:02x}")).collect()}
pub fn json(card:&Card,card_key:Pubkey,coin:Pubkey,suffix:&str,name:&str)->String{
 let sym=symbol(&card.original_name);
 format!("{{\"name\":{},\"symbol\":{},\"image\":{},\"description\":{},\"properties\":{{\"category\":\"image\",\"files\":[{{\"uri\":{}}}],\"source\":{{\"card\":{},\"nft\":{},\"coin\":{},\"original_name\":{},\"suffix\":{},\"image_sha256\":{}}},\"supply\":\"1000000000\",\"decimals\":6}}}}",quoted(name),quoted(&sym),quoted(&card.image_uri),quoted(&format!("Created from {}. The original card NFT is permanently locked.",card.original_name)),quoted(&card.image_uri),quoted(&card_key.to_string()),quoted(&card.nft_mint.to_string()),quoted(&coin.to_string()),quoted(&card.original_name),quoted(suffix),quoted(&hex(&card.image_hash)))
}
pub fn uri(json:&str)->String{
 // CIDv1 / raw / sha2-256. Upload these exact JSON bytes as one raw IPFS block.
 let digest=solana_sha256_hasher::hash(json.as_bytes());
 let mut bytes=vec![1u8,0x55,0x12,0x20];bytes.extend_from_slice(digest.as_ref());
 let alphabet=b"abcdefghijklmnopqrstuvwxyz234567";let mut encoded=String::from("ipfs://b");let mut accumulator=0u32;let mut bits=0u32;
 for byte in bytes{accumulator=(accumulator<<8)|byte as u32;bits+=8;while bits>=5{bits-=5;encoded.push(alphabet[((accumulator>>bits)&31)as usize]as char);}accumulator&=(1<<bits)-1;}
 if bits>0{encoded.push(alphabet[((accumulator<<(5-bits))&31)as usize]as char);}encoded
}
fn string(data:&mut Vec<u8>,value:&str){data.extend_from_slice(&(value.len()as u32).to_le_bytes());data.extend_from_slice(value.as_bytes());}
pub fn create<'info>(metadata:AccountInfo<'info>,mint:AccountInfo<'info>,authority:AccountInfo<'info>,payer:AccountInfo<'info>,system:AccountInfo<'info>,rent:AccountInfo<'info>,program:AccountInfo<'info>,name:&str,symbol:&str,uri:&str,seeds:&[&[u8]])->Result<()>{
 require!(name.len()<=32&&symbol.len()<=10&&uri.len()<=200,LaunchError::Metadata);
 let mut data=vec![33u8];string(&mut data,name);string(&mut data,symbol);string(&mut data,uri);
 data.extend_from_slice(&0u16.to_le_bytes());data.extend_from_slice(&[0,0,0,0,0]); // no royalties/creators/collection/uses; immutable; no collection details
 let ix=Instruction{program_id:PROGRAM,accounts:vec![AccountMeta::new(*metadata.key,false),AccountMeta::new_readonly(*mint.key,false),AccountMeta::new_readonly(*authority.key,true),AccountMeta::new(*payer.key,true),AccountMeta::new_readonly(*authority.key,true),AccountMeta::new_readonly(*system.key,false),AccountMeta::new_readonly(*rent.key,false)],data};
 invoke_signed(&ix,&[metadata,mint,authority.clone(),payer,authority,system,rent,program],&[seeds])?;Ok(())
}
pub fn card_json(card:&Card,card_key:Pubkey)->String{
 format!("{{\"name\":{},\"symbol\":\"CARDNFT\",\"image\":{},\"description\":\"Unique card for the Pack a Buck Solana demo.\",\"properties\":{{\"category\":\"image\",\"files\":[{{\"uri\":{}}}],\"source\":{{\"card\":{},\"nft\":{},\"image_sha256\":{}}}}}}}",quoted(&card.original_name),quoted(&card.image_uri),quoted(&card.image_uri),quoted(&card_key.to_string()),quoted(&card.nft_mint.to_string()),quoted(&hex(&card.image_hash)))
}
